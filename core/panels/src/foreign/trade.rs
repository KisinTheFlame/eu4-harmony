use super::*;
use eu4_harmony_core_domain::foreign::{Trade, TradeDestination};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{application::idler, Application, GuiElement},
    points::Point,
};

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
    crate::host().center(m, idler, destination.province)?;
    if open {
        crate::host().open_trade(m, idler, destination.node)?;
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

pub(crate) struct RightPress {
    context: panels::PublicationRoot,
    lifetime: panels::BindingLifetime,
    action: Local,
}

pub(crate) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    DISPLAYS.with_borrow(|map| {
        let display = map.get(&Page::Trade)?;
        let Binding::Local(action @ (Local::TradeNode(_) | Local::Diplomacy(_))) = display.canvas.intent(button)? else { return None };
        Some(RightPress { context: display.canvas.owner()?.1, lifetime: panels::actions::published(button)?.lifetime(), action: action.clone() })
    })
}

impl RightPress {
    pub(crate) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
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

impl View<'_, '_> {
    pub(super) fn trade_shields(&mut self, trade: Option<&Trade>) -> Result<()> {
        for (list, empty, shields) in [
            (c"trade_our_embargoes_list", c"trade_our_embargoes_none", trade.map(|t| &t.shields.outgoing)),
            (c"trade_embargoes_on_us_list", c"trade_embargoes_on_us_none", trade.map(|t| &t.shields.incoming)),
            (c"transferring_trade_list", c"transferring_trade_none", trade.map(|t| &t.shields.transfers)),
        ] {
            let w = self.widgets();
            let at = w.overlapping_box(self.window().addr(), list)?;
            self.field(LabelNode::new(empty, None, TipSpec::Empty).show(Scripted(shields.is_some_and(|s| s.is_empty()))))?;
            if at == 0 {
                continue;
            }
            let Some(shields) = shields else {
                self.clear_group(at)?;
                w.visible(at, false)?;
                continue;
            };
            let rows = shields.iter().enumerate().map(|(i, s)| RowSpec::new(i, b"countrytradeview_embargoeitem").slot(s.tag.0));
            w.visible(at, true)?;
            self.group_at(at, rows, |row, i| {
                let item = &shields[i];
                let Some(b) = w.button_or_shield(row.window().addr(), c"shield")? else { return Ok(()) };
                let node = if w.row_country_shield(row.idler().addr(), row.window().addr(), b, item.tag, true)? {
                    w.set(b.0, LEFT_CLICKS, &[b.0, 1])?;
                    w.set(b.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[b.0, 0])?;
                    ButtonNode::local(c"shield", Local::Diplomacy(item.tag), &item.tip)
                } else {
                    ButtonNode::new(c"shield", available(None), TipSpec::Empty).show(RowScripted(false)).hidden(HiddenEnablement::ForceDisabled)
                };
                row.button_at(b, node, |_, _| Ok(()))
            })?;
        }
        Ok(())
    }

    pub(super) fn trade(&mut self, t: &Trade, state: &State) -> Result<()> {
        self.trade_shields(Some(t))?;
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
            self.label_tip(name, value, tip)?;
            if let Some(name) = label {
                self.field(LabelNode::new(name, None, tip))?;
            }
            if let Some(name) = icon {
                self.image(IconNode::new(name, tip))?;
            }
        }
        self.image(IconNode::new(c"trade_income_from_trade_pie", &tips.pie))?;
        self.button(ButtonNode::new(c"promote_mercantilism", t.promote.click(), (&t.promote.tooltip, &t.promote_delayed)))?;
        let selected = t.nodes.iter().find(|n| state.merchant.is_open(n.location));
        let Some(mut list) = self.subwindow(b"trade_node_list_window", None)? else { return Ok(()) };
        // Keep the list current while the merchant picker covers it.
        list.widgets().window(list.window().addr(), selected.is_none())?;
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
            list.local(name, Local::Sort(sort), TipSpec::Empty)?;
        }
        let nodes = state.sort.sorted(
            &t.nodes,
            |column, a, b| match column {
                Sort::Home => b.home.cmp(&a.home),
                Sort::Available => b.may_send.cmp(&a.may_send),
                Sort::Collect => b.collects.cmp(&a.collects),
                Sort::Merchant => b.mission.cmp(&a.mission),
                Sort::Power => b.power.cmp(&a.power),
                Sort::Total => b.total.cmp(&a.total),
                Sort::Value => b.value.cmp(&a.value),
                Sort::Income => b.income.cmp(&a.income),
                _ => a.name.as_bytes().cmp(b.name.as_bytes()),
            },
            |_, _| std::cmp::Ordering::Equal,
        );
        list.list(b"tradenode_list", b"trade_node_item", nodes.iter().map(|n| n.location as usize), |row, i| {
            let n = nodes[i];
            row.label(c"location", &n.name)?;
            row.paint_button(ButtonNode::local(c"goto_tradenode_button", Local::TradeNode(n.destination), TipSpec::Empty), |w, b| {
                w.set(b.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[b.0, 1])
            })?;
            let w = row.widgets();
            let window = row.window().addr();
            if let Some(b) = w.button(window, c"shield")? {
                let node = if let Some(tag) = n.leader.filter(|tag| tag.normal()) {
                    if w.row_country_shield(row.idler().addr(), window, b, tag, true)? {
                        w.set(b.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[b.0, 1])?;
                        ButtonNode::local(c"shield", Local::Diplomacy(tag), &n.leader_tip)
                    } else {
                        ButtonNode::new(c"shield", Click::Inactive, &n.leader_tip).show(RowScripted(false)).keep_receiver()
                    }
                } else {
                    w.set(b.0, GuiElement::INDEX, &[b.0, 0])?;
                    ButtonNode::new(c"shield", Click::Inactive, TipSpec::Empty).show(RowScripted(false))
                };
                row.button_at(b, node, |_, _| Ok(()))?;
            }
            for (name, value, tip) in [
                (c"income", &n.income_label, &n.income_tip),
                (c"total_power", &n.total_label, &n.total_tip),
                (c"current_power", &n.power_label, &n.power_tip),
                (c"current_value", &n.value_label, &n.value_tip),
            ] {
                row.label_tip(name, value, tip)?;
            }
            // The node button behind the indicators receives left clicks.
            let indicator =
                IconNode::new(c"income_indicator", n.income_frame.map(|_| &n.indicator_tip)).show(Scripted(n.income_frame.is_some())).frame(n.income_frame);
            let mission = IconNode::new(c"trader_mission", &n.mission_tip).frame(Some(match n.mission {
                None => 1,
                Some(false) => 2,
                Some(true) => 3,
            }));
            for node in [indicator, mission] {
                row.paint(node, |w, icon| w.set(icon.0, LEFT_CLICKS, &[icon.0, 0]))?;
            }
            let click = available(n.may_send.then_some(Local::Merchant(Some(n.location)).into()));
            row.captioned(ButtonNode::new(c"send_merchant", click, &n.send_tip), &n.send_label)
        })?;
        let Some(mut popup) = self.subwindow(b"send_merchant_window", Some(selected.is_some()))? else { return Ok(()) };
        let Some(node) = selected else { return Ok(()) };
        popup.label(c"trade_node", &node.name)?;
        for size in [b"normal".as_slice(), b"large", b"huge"] {
            let Some(mut window) = popup.subwindow(size, None)? else { continue };
            window.local(c"cancel_button", Local::Merchant(None), TipSpec::Empty)?;
            window.button(ButtonNode::new(c"recall_button", node.recall.click(), node.recall.tip()))?;
            for (list, choice, delayed) in
                [(b"office_list".as_slice(), &node.collect, &node.collect_delayed), (b"transit_list", &node.transfer, &node.transfer_delayed)]
            {
                window.list(list, b"envoy_item", [node.location as usize], |row, _| {
                    row.captioned(ButtonNode::new(c"item", choice.click(), (&choice.tooltip, delayed)), &node.merchant_name)
                })?;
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
            objects::{
                gui::{classes, globals, overlapping},
                GuiWindow,
            },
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
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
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
        let _guard = panels::test_publication_lock();
        let root_id = panels::panel_bus().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
        image.u64(globals::MANAGER, 1);
        let mut canvas = HostReconciler::<Binding>::default();
        canvas.attach(m, HostWindowId::from_addr(root.at()), root_id);
        let w = WidgetPass::new(m, &|| true);
        canvas.begin_pass(&w, IdlerId::from_addr(0)).unwrap().trade_shields(None).unwrap();
        for offset in [0x100, 0x200, 0x300] {
            assert_eq!(m.u16(root.at() + offset + 8).unwrap(), 0x101);
        }
        for offset in [0x400, 0x600, 0x800] {
            assert_eq!(m.u8(root.at() + offset + 9).unwrap(), 1);
        }
        assert!(canvas.pending_actions().is_empty());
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
