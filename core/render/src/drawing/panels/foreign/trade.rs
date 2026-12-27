use super::{
    panels::{self, widgets::FrameTarget},
    Binding, DisplayedObjectId, Local, Page, Paint, Row, Sort, DISPLAYS,
};
use crate::drawing::panels::tooltips::TipSet;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{application::idler, gui::overlapping, Application, GuiElement},
    points::Point,
};
use eu4_harmony_core_world::domain::foreign::{Trade, TradeDestination};

pub(super) const LEFT_CLICKS: usize = 0x168;
const FOCUSED_PROVINCE: usize = 0x28;

pub(super) fn focus_point() -> Point {
    Point::keep(0x101e3d4, "48 8b 81 30 03 00 00 48 8b 88 60 03 00 00 8b 82 dc 00 00 00 89 41 28", "Focus a trade node on the graphical map").uses(&[
        idler::APPLICATION,
        Application::MAP,
        FOCUSED_PROVINCE,
    ])
}

pub(super) fn navigate(m: &Memory, idler: usize, destination: TradeDestination, open: bool) -> Result<()> {
    if idler == 0 {
        return Ok(());
    }
    crate::drawing::meshes::picking::center(m, idler, destination.province)?;
    if open {
        crate::drawing::alerts::open_trade(m, idler, destination.node)?;
    } else {
        focus(m, idler, destination.province)?;
    }
    panels::scene_changed();
    Ok(())
}

fn focus(m: &Memory, idler: usize, province: panels::ProvinceId) -> Result<()> {
    if let Some(app) = Application::from_addr(m.ptr(idler + idler::APPLICATION)?) {
        if let Some(map) = app.map(m)? {
            m.write(map.addr() + FOCUSED_PROVINCE, &province.get().to_le_bytes())?;
        }
    }
    Ok(())
}

pub(in crate::drawing::panels) struct RightPress {
    context: panels::PublicationRoot,
    lifetime: panels::BindingLifetime,
    action: Local,
}

pub(in crate::drawing::panels) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    DISPLAYS.with_borrow(|map| {
        let display = map.get(&Page::Trade)?;
        let Binding::Local(action @ (Local::TradeNode(_) | Local::Diplomacy(_))) = display.buttons.intent(button)? else { return None };
        Some(RightPress { context: display.context?, lifetime: panels::actions::published(button)?.lifetime(), action: action.clone() })
    })
}

impl RightPress {
    pub(in crate::drawing::panels) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(now) = right_press(button, true) else { return Ok(()) };
        if self.lifetime != now.lifetime
            || self.action != now.action
            || !self.context.same_context(&now.context)
            || !panels::ordered_root().is_some_and(|root| root.same_context(&self.context))
        {
            return Ok(());
        }
        match self.action {
            Local::TradeNode(Some(destination)) => navigate(m, idler, destination, true),
            Local::TradeNode(None) => Ok(()),
            Local::Diplomacy(tag) => panels::open_diplomacy(m, idler, tag),
            _ => Ok(()),
        }
    }
}

impl Paint<'_> {
    pub(super) fn trade_shields(&mut self, root: usize, trade: Option<&Trade>) -> Result<()> {
        for (list, empty, shields) in [
            (c"trade_our_embargoes_list", c"trade_our_embargoes_none", trade.map(|t| &t.shields.outgoing)),
            (c"trade_embargoes_on_us_list", c"trade_embargoes_on_us_none", trade.map(|t| &t.shields.incoming)),
            (c"transferring_trade_list", c"transferring_trade_none", trade.map(|t| &t.shields.transfers)),
        ] {
            let at = self.widgets.overlapping_box(root, list)?;
            if let Some(label) = self.widgets.label(root, empty)? {
                self.widgets.scripted(label.0, shields.is_some_and(|s| s.is_empty()))?;
            }
            if at == 0 {
                continue;
            }
            self.boxes.insert(at);
            let group = self.display.icons.entry(at).or_default();
            let Some(shields) = shields else {
                // The next viewer has no publication yet. Discard the old
                // receivers together with the rows that owned them.
                group.clear(&self.widgets, at)?;
                self.widgets.visible(at, false)?;
                continue;
            };
            let keys = shields.iter().map(|s| s.tag.0).collect();
            let rows = group.update(&self.widgets, at, b"countrytradeview_embargoeitem", keys)?;
            self.widgets.visible(at, true)?;
            for (window, shield) in rows.into_iter().zip(shields) {
                let Some(button) = self.widgets.button_or_shield(window, c"shield")? else { continue };
                if self.widgets.row_country_shield(self.idler, window, button, shield.tag, true)? {
                    self.widgets.set(button.0, LEFT_CLICKS, &[button.0, 1])?;
                    self.widgets.set(button.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[button.0, 0])?;
                    self.bind(button, Binding::Local(Local::Diplomacy(shield.tag)))?;
                    self.tips.tip(button.0, &shield.tip);
                } else {
                    self.widgets.enabled(button, false)?;
                    self.widgets.row_scripted(window, button.0, false)?;
                }
            }
            self.widgets.set(at, overlapping::FORMAT, &[at])?;
        }
        self.display.icons.retain(|at, _| self.boxes.contains(at));
        Ok(())
    }

    pub(super) fn trade(&mut self, root: usize, t: &Trade) -> Result<()> {
        self.trade_shields(root, Some(t))?;
        let tips = &t.tips;
        for (name, label, icon, value, tip) in [
            (c"trade_efficiency_value", Some(c"trade_efficiency_label"), Some(c"trade_efficiency_icon"), &t.efficiency, &tips.efficiency),
            (c"trade_range_value", Some(c"trade_range_label"), Some(c"trade_range_icon"), &t.range, &tips.range),
            (c"trade_steering_value", Some(c"trade_steering_label"), Some(c"trade_steering_icon"), &t.steering, &tips.steering),
            (c"global_trade_power_value", Some(c"global_trade_power_label"), Some(c"global_trade_power_icon"), &t.global, &tips.global),
            (c"mercantilism_value", Some(c"mercantilism_label"), None, &t.mercantilism, &tips.mercantilism),
            (c"trade_income_from_trade_value", None, None, &t.income, &tips.income),
            (c"trade_our_embargoes_efficiency_value", None, None, &t.embargo, &tips.embargo),
            (c"privateer_value", Some(c"privateer_label"), None, &t.privateer, &tips.privateer),
            (c"inland_merchant_value", Some(c"inland_merchant_label"), None, &t.inland, &tips.inland),
            (c"global_tradegoods_value", Some(c"global_tradegoods_label"), None, &t.goods, &tips.goods),
        ] {
            let at = self.label(root, name, value.as_bytes())?;
            self.tips.tip(at, tip);
            if let Some(name) = label {
                if let Some(field) = self.widgets.label(root, name)? {
                    self.tips.tip(field.0, tip);
                }
            }
            if let Some(name) = icon {
                if let Some(icon) = self.widgets.icon(root, name)? {
                    self.tips.tip(icon.0, tip);
                }
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"trade_income_from_trade_pie")? {
            self.tips.tip(icon.0, &tips.pie);
        }
        if let Some(button) = self.widgets.button(root, c"promote_mercantilism")? {
            self.order(button, &t.promote)?;
            self.tips.pair(button.0, &t.promote.tooltip, &t.promote_delayed);
        }
        let list = self.widgets.subwindow(root, b"trade_node_list_window")?;
        if list == 0 {
            return Ok(());
        }
        let selected = t.nodes.iter().find(|n| Some(n.location) == self.display.state.merchant);
        self.widgets.window(list, selected.is_none())?;
        for (name, sort) in [
            (c"sort_name", Sort::Name),
            (c"sort_shield", Sort::Home),
            (c"sort_send", Sort::Available),
            (c"sort_income_indicator", Sort::Collect),
            (c"sort_trader", Sort::Merchant),
            (c"sort_income", Sort::Income),
            (c"sort_current_power", Sort::Power),
            (c"sort_total_power", Sort::Total),
            (c"sort_current_value", Sort::Value),
        ] {
            self.button(list, name, Local::Sort(sort))?;
        }
        let mut nodes = t.nodes.iter().collect::<Vec<_>>();
        let state = &self.display.state;
        nodes.sort_by(|a, b| {
            let order = match state.sort {
                Sort::Home => b.home.cmp(&a.home),
                Sort::Available => b.may_send.cmp(&a.may_send),
                Sort::Collect => b.collects.cmp(&a.collects),
                Sort::Merchant => b.mission.cmp(&a.mission),
                Sort::Power => b.power.cmp(&a.power),
                Sort::Total => b.total.cmp(&a.total),
                Sort::Value => b.value.cmp(&a.value),
                Sort::Income => b.income.cmp(&a.income),
                _ => a.name.as_bytes().cmp(b.name.as_bytes()),
            };
            if state.reverse {
                order.reverse()
            } else {
                order
            }
        });
        let windows = self.rows(list, b"tradenode_list", b"trade_node_item", nodes.iter().map(|n| Row::Node(n.location)))?;
        for (w, n) in windows.into_iter().zip(nodes) {
            self.label(w, c"location", n.name.as_bytes())?;
            if let Some(button) = self.widgets.button(w, c"goto_tradenode_button")? {
                self.widgets.set(button.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[button.0, 1])?;
                self.bind(button, Binding::Local(Local::TradeNode(n.destination)))?;
            }
            if let Some(button) = self.widgets.button(w, c"shield")? {
                if let Some(tag) = n.leader.filter(|tag| tag.normal()) {
                    if self.widgets.row_country_shield(self.idler, w, button, tag, true)? {
                        self.widgets.set(button.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[button.0, 1])?;
                        self.bind(button, Binding::Local(Local::Diplomacy(tag)))?;
                    } else {
                        self.widgets.row_scripted(w, button.0, false)?;
                    }
                    self.tips.tip(button.0, &n.leader_tip);
                } else {
                    self.widgets.set(button.0, GuiElement::INDEX, &[button.0, 0])?;
                    self.widgets.row_scripted(w, button.0, false)?;
                }
            }
            for (name, value, tip) in [
                (c"income", &n.income_label, &n.income_tip),
                (c"total_power", &n.total_label, &n.total_tip),
                (c"current_power", &n.power_label, &n.power_tip),
                (c"current_value", &n.value_label, &n.value_tip),
            ] {
                let at = self.label(w, name, value.as_bytes())?;
                self.tips.tip(at, tip);
            }
            if let Some(icon) = self.widgets.icon(w, c"income_indicator")? {
                self.widgets.scripted(icon.0, n.income_frame.is_some())?;
                if let Some(frame) = n.income_frame {
                    self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                    self.tips.tip(icon.0, &n.indicator_tip);
                }
                // The node button behind the indicator receives left clicks.
                self.widgets.set(icon.0, LEFT_CLICKS, &[icon.0, 0])?;
            }
            if let Some(icon) = self.widgets.icon(w, c"trader_mission")? {
                self.widgets.frame(
                    FrameTarget::Icon(icon),
                    match n.mission {
                        None => 1,
                        Some(false) => 2,
                        Some(true) => 3,
                    },
                )?;
                self.widgets.set(icon.0, LEFT_CLICKS, &[icon.0, 0])?;
                self.tips.tip(icon.0, &n.mission_tip);
            }
            if let Some(button) = self.widgets.button(w, c"send_merchant")? {
                self.caption(button, &n.send_label)?;
                self.tips.tip(button.0, &n.send_tip);
                if n.may_send {
                    self.bind(button, super::Binding::Local(Local::Merchant(Some(n.location))))?;
                } else {
                    self.widgets.enabled(button, false)?;
                }
            }
        }
        let popup = self.widgets.subwindow(root, b"send_merchant_window")?;
        self.widgets.window(popup, selected.is_some())?;
        if popup == 0 {
            return Ok(());
        }
        let Some(node) = selected else { return Ok(()) };
        self.label(popup, c"trade_node", node.name.as_bytes())?;
        for size in [b"normal".as_slice(), b"large", b"huge"] {
            let window = self.widgets.subwindow(popup, size)?;
            if window == 0 {
                continue;
            }
            self.button(window, c"cancel_button", Local::Merchant(None))?;
            self.choice(window, c"recall_button", &node.recall)?;
            for (list, choice, delayed) in
                [(b"office_list".as_slice(), &node.collect, &node.collect_delayed), (b"transit_list", &node.transfer, &node.transfer_delayed)]
            {
                for row in self.rows(window, list, b"envoy_item", std::iter::once(Row::Node(node.location)))? {
                    if let Some(button) = self.widgets.button(row, c"item")? {
                        self.caption(button, &node.merchant_name)?;
                        self.order(button, choice)?;
                        self.tips.pair(button.0, &choice.tooltip, delayed);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn pending_trade_clears_all_shields_and_hides_both_boxes_and_empty_labels() {
        use eu4_harmony_core_native::{
            objects::{gui::classes, GuiWindow},
            test_image::Image,
        };
        extern "C" fn find(root: usize, name: *const std::ffi::c_char) -> usize {
            match unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes() {
                b"trade_our_embargoes_list" => root + 0x100,
                b"trade_embargoes_on_us_list" => root + 0x200,
                b"transferring_trade_list" => root + 0x300,
                b"trade_our_embargoes_none" => root + 0x400,
                b"trade_embargoes_on_us_none" => root + 0x600,
                b"transferring_trade_none" => root + 0x800,
                _ => 0,
            }
        }
        extern "C" fn clear(at: usize) {
            unsafe { *((at + 8) as *mut u8) = 1 }
        }
        extern "C" fn hide(at: usize) {
            unsafe { *((at + 9) as *mut u8) = 1 }
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::OVERLAPPING_BOX + overlapping::CLEAR, clear as *const () as u64)
            .u64(classes::OVERLAPPING_BOX + GuiElement::HIDE, hide as *const () as u64)
            .u64(classes::TEXT_BOX + GuiElement::HIDE, hide as *const () as u64);
        let vtable = Object::new(0x100).u64(GuiWindow::FIND_OVERLAPPING_BOX, find as *const () as u64).u64(GuiWindow::FIND_TEXT, find as *const () as u64);
        let root = Object::new(0xa00).points_to(0, vtable);
        for offset in [0x100, 0x200, 0x300] {
            root.set(offset, &m.at(classes::OVERLAPPING_BOX).to_le_bytes());
        }
        for offset in [0x400, 0x600, 0x800] {
            root.set(offset, &m.at(classes::TEXT_BOX).to_le_bytes());
        }
        let mut display = super::super::Display::default();
        let mut paint = Paint {
            widgets: panels::widgets::WidgetPass::new(m, &|| true),
            page: Page::Trade,
            idler: 0,
            display: &mut display,
            tips: Default::default(),
            wanted: Default::default(),
            boxes: Default::default(),
        };
        paint.trade_shields(root.at(), None).unwrap();
        for offset in [0x100, 0x200, 0x300] {
            assert_eq!(m.u16(root.at() + offset + 8).unwrap(), 0x101);
        }
        for offset in [0x400, 0x600, 0x800] {
            assert_eq!(m.u8(root.at() + offset + 9).unwrap(), 1);
        }
        assert!(paint.wanted.is_empty());
    }

    #[test]
    fn trade_focus_writes_only_the_map_province_when_attached() {
        let m = Memory { base: 0 };
        let province = panels::ProvinceId::new(183).unwrap();
        let map = Object::new(FOCUSED_PROVINCE + 8).u64(FOCUSED_PROVINCE, u64::MAX);
        let app = Object::new(Application::MAP + 8);
        let owner = Object::new(idler::APPLICATION + 8);
        focus(&m, owner.at(), province).unwrap();
        owner.set(idler::APPLICATION, &app.at().to_le_bytes());
        focus(&m, owner.at(), province).unwrap();
        assert_eq!(m.u32(map.at() + FOCUSED_PROVINCE).unwrap(), u32::MAX);
        app.set(Application::MAP, &map.at().to_le_bytes());
        focus(&m, owner.at(), province).unwrap();
        assert_eq!(m.u32(map.at() + FOCUSED_PROVINCE).unwrap(), province.get());
        assert_eq!(m.u32(map.at() + FOCUSED_PROVINCE + 4).unwrap(), u32::MAX);
    }
}
