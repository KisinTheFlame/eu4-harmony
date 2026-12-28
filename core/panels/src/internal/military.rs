use super::*;
use eu4_harmony_core_domain::internal::Military;
use eu4_harmony_core_native::objects::{GuiElement, GuiTextBox};
const SHIFTED: usize = 0xaf8;
const SHOW_POSITION: usize = 0x52c;
const SLIDE_START: usize = 0x53c;
const SLIDE_TARGET: usize = 0x544;
const SET_TEXT_POSITION: usize = 0x168;
const MOVE_SCROLLBAR: eu4_harmony_core_native::points::GameFunction<2> = eu4_harmony_core_native::points::GameFunction::at(0x15545c0);
use eu4_harmony_core_native::objects::gui::GuiTextRenderer;

/// Moving a text renderer also moves the scrollbar to its new right edge.
pub(crate) fn move_label(w: &WidgetPass, label: panels::widgets::Label, target: eu4_harmony_core_domain::input::GuiPos) -> Result<()> {
    let m = w.m;
    let renderer = m.ptr(label.0 + GuiTextBox::RENDERER)?;
    if renderer != 0 {
        let xy = target.xy();
        w.set(renderer, SET_TEXT_POSITION, &[renderer, xy.as_ptr() as usize])?;
        let bar = m.ptr(label.0 + GuiTextBox::SCROLLBAR)?;
        if bar != 0 {
            let pos = renderer + GuiTextRenderer::POS;
            let right = m.i32(pos)?.saturating_add(m.i32(renderer + GuiTextRenderer::WIDTH)?);
            let packed = right as u32 as usize | ((m.i32(pos + 4)? as u32 as usize) << 32);
            MOVE_SCROLLBAR.call(m, [bar, packed])?;
            w.check()?;
        }
    }
    Ok(())
}

const UNIT_PICKER: usize = 0x660;
const DOCTRINES: usize = 0x668;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xfbc2ff, "45 38 a6 f8 0a 00 00", "Professionalism layout already applied").uses(&[SHIFTED]),
        Point::keep(0x82069e, "48 8b 01 48 8b 91 2c 05 00 00 ff 50 30", "Reset country page position to show_position on close")
            .uses(&[SHOW_POSITION, GuiWindow::SET_POSITION]),
        Point::keep(0x1546dae, "4c 89 87 3c 05 00 00 48 89 9f 44 05 00 00", "Window slide endpoints").uses(&[SLIDE_START, SLIDE_TARGET]),
        Point::keep(0xfbc31e, "ff 90 58 01 00 00", "Professionalism window size").uses(&[GuiWindow::GET_SIZE]),
        Point::keep(0xfbc420, "48 8b 88 18 01 00 00 8b 91 20 02 00 00 44 8b 81 24 02 00 00", "Military title position")
            .uses(&[GuiTextBox::RENDERER, GuiTextRenderer::POS]),
        Point::keep(0xfbc441, "48 8b 82 68 01 00 00", "Move military title").uses(&[SET_TEXT_POSITION]),
        Point::keep(0xfbc44e, "48 8b 8b a0 01 00 00", "Military title scrollbar").uses(&[GuiTextBox::SCROLLBAR]),
        Point::keep(0xfbc46e, "8b 80 38 02 00 00", "Right edge of military title").uses(&[GuiTextRenderer::WIDTH]),
        Point::keep(MOVE_SCROLLBAR, "48 83 ec 28 66 0f 6e c2 0f 5b c0 48 c1 ea 20", "Set scrollbar position"),
        Point::keep(0xfbc484, "e8 37 81 59 00", "Move the military title scrollbar"),
        Point::keep(0xfb2f2b, "48 8b b9 90 02 00 00", "Set the land unit button caption"),
        Point::keep(0xfb2f4d, "ff 92 98 02 00 00", "Preserve the land unit button font"),
        Point::keep(0xfba625, "48 8b 89 60 06 00 00", "Military unit selection window").uses(&[UNIT_PICKER]),
        Point::keep(0xfaf650, "48 8b 8b 68 06 00 00 48 8b 01", "Military doctrine chooser back button").uses(&[DOCTRINES]),
    ]
}

pub(super) fn close_pickers(m: &Memory, page: usize, host: HostWindowId) {
    let valid = || {
        panels::on_gui_thread()
            && m.ptr(page) == Ok(m.at(classes::DOMESTIC_VIEW))
            && m.ptr(page + panels::ROOT) == Ok(host.addr())
            && m.u8(host.addr() + GuiWindow::DEAD) == Ok(0)
    };
    let widgets = WidgetPass::new(m, &valid);
    for offset in [UNIT_PICKER, DOCTRINES] {
        if !valid() {
            break;
        }
        let Ok(picker) = m.ptr(page + offset) else { continue };
        if picker != 0 && m.u8(picker + GuiWindow::DEAD) == Ok(0) {
            let _ = widgets.window(picker, false);
        }
    }
}

impl View<'_, '_> {
    fn military_layout(&mut self, page: usize, drilling: bool) -> Result<usize> {
        let w = self.widgets();
        let root = self.window().addr();
        let m = w.m;
        let prof = w.subwindow(root, b"army_professionalism")?;
        w.window(prof, drilling)?;
        let background = w.icon(root, c"CoCbackground")?;
        if let Some(icon) = w.icon(root, c"background")? {
            w.scripted(icon.0, !drilling)?;
        }
        if let Some(icon) = background {
            w.scripted(icon.0, drilling)?;
        }
        if prof == 0 {
            return Ok(0);
        }
        let mut size = [0i32; 2];
        w.call(prof, GuiWindow::GET_SIZE, &[prof, size.as_mut_ptr() as usize])?;
        let packed = |x: i32, y: i32| x as u32 as usize | ((y as u32 as usize) << 32);
        if (m.u8(page + SHIFTED)? != 0) != drilling {
            let dy = if drilling { size[1] } else { -size[1] };
            let shift = |at: usize, element: usize, slot: usize, delta: i32| -> Result<()> {
                let mut pos = [0i32; 2];
                w.call(element, GuiElement::PLACED, &[element, pos.as_mut_ptr() as usize])?;
                let [x, y] = eu4_harmony_core_domain::input::GuiPos::from_raw(pos).xy();
                w.set(at, slot, &[at, packed(x, y.saturating_add(delta))])
            };
            if let Some(icon) = background {
                shift(icon.0, icon.0, GuiElement::PLACE, -dy)?;
            }
            if let Some(b) = w.button(root, c"close_button")? {
                shift(b.0, b.0, GuiElement::PLACE, -dy)?;
            }
            if let Some(title) = w.label(root, c"window_title")? {
                let renderer = m.ptr(title.0 + GuiTextBox::RENDERER)?;
                if renderer != 0 {
                    let pos = renderer + GuiTextRenderer::POS;
                    let target = eu4_harmony_core_domain::input::GuiPos::new(m.i32(pos)?, m.i32(pos + 4)?.saturating_sub(dy));
                    move_label(w, title, target)?;
                }
            }
            let doctrine = m.ptr(page + DOCTRINES)?;
            if doctrine != 0 {
                shift(doctrine, doctrine + GuiWindow::GUI, GuiWindow::SET_POSITION, dy)?;
            }
            m.write(page + SHIFTED, &[u8::from(drilling)])?;
        }
        // Closing another tab restores the root independently of the shifted children.
        let show_y = m.i32(root + SHOW_POSITION + 4)?;
        let wanted_y = show_y.saturating_add(if drilling { size[1] } else { 0 });
        let gui = root + GuiWindow::GUI;
        let mut pos = [0i32; 2];
        w.call(gui, GuiElement::PLACED, &[gui, pos.as_mut_ptr() as usize])?;
        if pos[1] != wanted_y {
            w.set(root, GuiWindow::SET_POSITION, &[root, packed(pos[0], wanted_y)])?;
        }
        if m.i32(root + GuiWindow::SLIDE_STATE)? == 1 && (m.i32(root + SLIDE_START + 4)? != wanted_y || m.i32(root + SLIDE_TARGET + 4)? != wanted_y) {
            m.write(root + SLIDE_START + 4, &wanted_y.to_le_bytes())?;
            m.write(root + SLIDE_TARGET + 4, &wanted_y.to_le_bytes())?;
        }
        Ok(if drilling { prof } else { 0 })
    }

    pub(super) fn military(&mut self, page: usize, s: &Military, selection: Selection) -> Result<()> {
        let stats = &s.stats;
        for (icon, value, text, tip) in [
            (c"army_tradition_icon", c"army_tradition_value", &s.army_tradition, &stats.army_tradition),
            (c"navy_tradition_icon", c"navy_tradition_value", &s.navy_tradition, &stats.navy_tradition),
            (c"land_morale_icon", c"land_morale_value", &s.land_morale, &stats.land_morale),
            (c"naval_morale_icon", c"naval_morale_value", &s.naval_morale, &stats.naval_morale),
            (c"land_support_limit_icon", c"land_support_limit_value", &s.army_limit, &stats.army_limit),
            (c"naval_support_limit_icon", c"naval_support_limit_value", &s.navy_limit, &stats.navy_limit),
            (c"discipline_icon", c"discipline_value", &s.discipline, &stats.discipline),
            (c"defensiveness_icon", c"defensiveness_value", &s.defense, &stats.defense),
            (c"siegeability_icon", c"siegeability_value", &s.siege, &stats.siege),
            (c"combat_width_icon", c"combat_width_value", &s.width, &stats.width),
            (c"icon_military_tactics", c"military_tactics_value", &s.tactics, &stats.tactics),
            (c"naval_engagement_icon", c"naval_engagement_value", &s.stats.engagement_value, &stats.engagement),
            (c"ship_durability_icon", c"ship_durability_value", &s.stats.durability_value, &stats.durability),
            (c"cavalry_ratio_icon", c"cavalry_ratio_label", &s.stats.cavalry_value, &stats.cavalry),
        ] {
            self.icon_tip(icon, tip)?;
            self.label_tip(value, text, tip)?;
        }
        for (name, tip) in [
            (c"discipline_label", &stats.discipline),
            (c"defensiveness_label", &stats.defense),
            (c"siegeability_label", &stats.siege),
            (c"combat_width_label", &stats.width),
            (c"military_tactics_label", &stats.tactics),
            (c"ship_durability_label", &stats.durability),
            (c"cavalry_ratio_value", &stats.cavalry),
        ] {
            self.text_tip(name, tip)?;
        }
        let overview = &s.overview;
        self.label_tip(c"unit_types_label", &overview.technology.value, &overview.technology.tip)?;
        for (name, tip) in [
            (c"icon_cost", &overview.regiment_cost),
            (c"icon_cost_naval", &overview.ship_cost),
            (c"icon_power", &overview.power),
            (c"icon_power_naval", &overview.power),
            (c"icon_amount", &overview.amount),
            (c"icon_amount_naval", &overview.amount),
            (c"icon_fire_mod", &overview.fire),
            (c"icon_shock_mod", &overview.shock),
            (c"icon_cannons", &overview.cannons),
            (c"icon_hullsize", &overview.hull),
        ] {
            self.icon_tip(name, tip)?;
        }
        for ((icon, banner, names), row) in [
            (
                c"unit_type_infantry",
                c"military_overview_banner_1",
                [c"infantry_cost", c"infantry_power", c"infantry_fire", c"infantry_shock", c"infantry_count"],
            ),
            (c"unit_type_cavalry", c"military_overview_banner_2", [c"cavalry_cost", c"cavalry_power", c"cavalry_fire", c"cavalry_shock", c"cavalry_count"]),
            (
                c"unit_type_artillery",
                c"military_overview_banner_3",
                [c"artillery_cost", c"artillery_power", c"artillery_fire", c"artillery_shock", c"artillery_count"],
            ),
            (c"unit_type_bigship", c"military_overview_banner_4", [c"ship1_cost", c"ship1_power", c"ship1_fire", c"ship1_shock", c"ship1_count"]),
            (c"unit_type_smallship", c"military_overview_banner_5", [c"ship2_cost", c"ship2_power", c"ship2_fire", c"ship2_shock", c"ship2_count"]),
            (c"unit_type_galley", c"military_overview_banner_6", [c"ship3_cost", c"ship3_power", c"ship3_fire", c"ship3_shock", c"ship3_count"]),
            (c"unit_type_transport", c"military_overview_banner_7", [c"ship4_cost", c"ship4_power", c"ship4_fire", c"ship4_shock", c"ship4_count"]),
        ]
        .into_iter()
        .zip(&overview.rows)
        {
            self.icon_tip(icon, &row.kind.tip)?;
            self.icon_tip(banner, &row.kind.tip)?;
            for (name, column) in names.into_iter().zip([&row.cost, &row.power, &row.fire, &row.shock, &row.count]) {
                self.label_tip(name, &column.value, &column.tip)?;
            }
        }
        for (name, row) in [c"ship1_type_label", c"ship2_type_label", c"ship3_type_label", c"ship4_type_label"].into_iter().zip(&overview.rows[3..]) {
            self.label_tip(name, &row.kind.value, &row.kind.tip)?;
        }
        for (i, (name, picker)) in [c"infantry_type_button", c"cavalry_type_button", c"artillery_type_button"].into_iter().zip(&s.available).enumerate() {
            let intent = picker.active.then_some(Action::Local(Local::Units(i)));
            self.button(ButtonNode::new(name, click(intent), &picker.tooltip).caption(&picker.caption))?;
        }
        let units = if let Subpanel::Open(Local::Units(i)) = selection.popup { Some(i) } else { None };
        let [ruler, heir, consort] = &s.royal;
        let show_consort = consort.command.is_some() && ruler.command.is_none();
        for (index, (name, choice, available)) in [
            (c"button_recruit_general", &s.recruit[0], true),
            (c"button_recruit_admiral", &s.recruit[1], true),
            (c"button_recruit_conquistador", &s.recruit[2], true),
            (c"button_recruit_explorer", &s.recruit[3], true),
            (c"button_makerulergeneral", ruler, !show_consort),
            (c"button_makeheirgeneral", heir, true),
            (c"button_makeconsortgeneral", consort, show_consort),
        ]
        .into_iter()
        .enumerate()
        {
            let show = units.is_none() && available;
            let enabled = choice.command.is_some();
            let action = if show && enabled {
                Some(Action::Recruit(panels::map_prompts::leader::Request::new(index, None).ok_or("unknown leader button")?))
            } else {
                None
            };
            let receiver = if show { click(action) } else { Click::Decorative { enabled } };
            let mut node = ButtonNode::new(name, receiver, choice).show(Scripted(show));
            node.keep_receiver = true;
            self.button(node)?;
        }
        if let Some(mut picker) = self.picker(page, UNIT_PICKER, units.is_some())? {
            let picker_data = &s.available[units.unwrap()];
            for (name, tip) in [c"icon_fire", c"icon_shock", c"icon_morale", c"icon_tech"].into_iter().zip(&s.unit_headers) {
                picker.icon_tip(name, tip)?;
            }
            picker.label(c"description", &picker_data.description)?;
            picker.local(c"back_button", Local::Back, TipSpec::Empty)?;
            picker.button(ButtonNode::local(c"show_outdated_checkbox", Local::Outdated, TipSpec::Empty).frame(1 + i32::from(selection.outdated)))?;
            let rows: Vec<_> = picker_data.visible_rows(selection.outdated).collect();
            picker.list(b"domesticpanel_unit_select_list", b"domesticpanel_unit_selection_entry", rows.iter().map(|r| r.id as usize), |row, i| {
                let item = rows[i];
                row.label_tip(c"name", &item.name, &item.selection)?;
                row.label_tip(c"level_required", &item.required, &item.level_tip)?;
                let names = [c"fire_offensive", c"fire_defensive", c"shock_offensive", c"shock_defensive", c"morale_offensive", c"morale_defensive"];
                for (name, pip) in names.into_iter().zip(&item.pips) {
                    row.framed(name, pip.frame, &pip.tooltip)?;
                }
                row.command(c"unit_selection_button", &item.selection)
            })?;
        }
        self.command(c"mothball_all", &s.forts.mothball)?;
        self.command(c"activate_all", &s.forts.activate)?;
        self.label_tip(c"mothball_label", &s.forts.label, &s.forts.active)?;
        self.icon_tip(c"mothball_icon", &s.forts.active)?;
        self.button(choice(c"automatic_full_maintenance_checkbox", &s.forts.toggle).frame(1 + i32::from(s.forts.automatic)))?;
        self.button(choice(c"slacken_button", &s.slacken).frame(1 + i32::from(s.slackening)))?;
        if let Some(window) = GuiWindow::from_addr(self.military_layout(page, s.has_drilling)?) {
            let mut prof = self.at_window(window);
            prof.framed(c"army_professionalism_progress", s.professionalism_frame, &stats.progress)?;
            prof.icon_tip(c"army_professionalism_progress_frame", &stats.progress)?;
            prof.icon_tip(c"army_professionalism_icon", &stats.professionalism)?;
        }
        if let Some(mut window) = self.subwindow(b"leaderlist_window", None)? {
            window.leaders(s, selection.leader_sort)?;
        }
        let present = self.memory().ptr(page + DOCTRINES)? != 0;
        let doctrine = &s.doctrines;
        let intent = (present && doctrine.enabled).then_some(Action::Local(Local::Doctrine));
        let mut button = ButtonNode::new(c"naval_doctrine_button", click(intent), &doctrine.tip).show(Scripted(doctrine.frame.is_some()));
        button.frame = doctrine.frame;
        self.button(button)?;
        if let Some(mut popup) = self.picker(page, DOCTRINES, doctrine.enabled && selection.popup.is_open(Local::Doctrine))? {
            popup.local(c"back_button", Local::Back, TipSpec::Empty)?;
            popup.entries(b"domesticpanel_naval_doctrine_select_list", b"domesticpanel_naval_doctrine_selection_entry", &doctrine.rows, |row, item| {
                row.button(choice_closing(c"naval_doctrine_selection_button", &item.choice, AfterConfirm::ClosePopup).frame(item.frame)).map(drop)
            })?;
        }
        Ok(())
    }
    fn leaders(&mut self, s: &Military, sort: TableSort<usize>) -> Result<()> {
        for (name, pool) in [c"army_label", c"navy_label"].into_iter().zip(&s.upkeep) {
            self.label_tip(name, &pool.title, &pool.tip)?;
        }
        for (i, name) in [c"icon_leader_fire", c"icon_leader_shock", c"icon_leader_maneuver", c"icon_leader_siege"].into_iter().enumerate() {
            self.local(name, Local::SortLeader(i), &s.leader_headers[i])?;
        }
        // The game prepends each leader and favors the right half on ties.
        // Stable descending order over the original country order does both.
        let leaders = sort.sorted(&s.leaders, |by, a, b| a.pips[by].cmp(&b.pips[by]), |_, _| std::cmp::Ordering::Equal);
        self.list(b"leaderlist", b"leader_list_entry", leaders.iter().map(|item| item.id as usize), |row, i| {
            let item = leaders[i];
            row.label_tip(c"leader_name", &item.name, &item.overview)?;
            row.label_tip(c"leader_assignment", &item.assignment, &item.overview)?;
            let location = || Click::Bound(Action::LeaderLocation(item.location));
            row.button(ButtonNode::new(c"leader_banner2", location(), &item.overview))?;
            row.button(ButtonNode::new(c"leader_types", location(), &item.kind).frame(item.frame))?;
            let personality = item.personality.as_ref();
            row.image(
                IconNode::new(c"leader_personality", personality.map(|p| &p.tip))
                    .show(Scripted(personality.is_some()))
                    .texture(personality.map(|p| p.texture.as_bytes())),
            )?;
            row.framed(c"leader_gender", if item.female { 1 } else { 2 }, &item.overview)?;
            for (name, value) in [c"leader_fire", c"leader_shock", c"leader_maneuever", c"leader_siege"].into_iter().zip(item.pips) {
                row.framed(name, value + 1, &item.overview)?;
            }
            row.command(c"leader_dismiss", &item.dismiss)?;
            row.command(c"leader_detach", &item.detach)
        })
    }
}

impl<'m> View<'_, 'm> {
    fn picker(&mut self, page: usize, offset: usize, open: bool) -> Result<Option<View<'_, 'm>>> {
        let at = self.memory().ptr(page + offset)?;
        let Some(window) = GuiWindow::from_addr(at) else { return Ok(None) };
        self.widgets().window(at, open)?;
        if !open {
            return Ok(None);
        }
        self.widgets().set(at, GuiWindow::RAISE_NODE, &[at])?;
        Ok(Some(self.at_window(window)))
    }
}
