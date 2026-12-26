use super::{panels::widgets::FrameTarget, Local, Paint, Row, Sort};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::objects::GuiElement;
use eu4_harmony_core_world::domain::foreign::Trade;

pub(super) const LEFT_CLICKS: usize = 0x168;

impl Paint<'_> {
    pub(super) fn trade(&mut self, root: usize, t: &Trade) -> Result<()> {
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
            self.tip_full(at, &tip.main, &tip.delayed);
            if let Some(name) = label {
                if let Some(field) = self.widgets.label(root, name)? {
                    self.tip_full(field.0, &tip.main, &tip.delayed);
                }
            }
            if let Some(name) = icon {
                if let Some(icon) = self.widgets.icon(root, name)? {
                    self.tip_full(icon.0, &tip.main, &tip.delayed);
                }
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"trade_income_from_trade_pie")? {
            self.tip_full(icon.0, &tips.pie.main, &tips.pie.delayed);
        }
        if let Some(button) = self.widgets.button(root, c"promote_mercantilism")? {
            self.order(button, &t.promote)?;
            self.tip_full(button.0, &t.promote.tooltip, &t.promote_delayed);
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
            if let Some(button) = self.widgets.button(w, c"shield")? {
                if let Some(tag) = n.leader {
                    self.widgets.country_shield(self.idler, button, tag, true)?;
                    self.widgets.set(button.0, GuiElement::INDEX, &[button.0, tag.index() as usize])?;
                    self.tip(button.0, &n.leader_tip);
                } else {
                    self.widgets.set(button.0, GuiElement::INDEX, &[button.0, 0])?;
                    self.widgets.scripted(button.0, false)?;
                }
            }
            for (name, value, tip) in [
                (c"income", &n.income_label, &n.income_tip),
                (c"total_power", &n.total_label, &n.total_tip),
                (c"current_power", &n.power_label, &n.power_tip),
                (c"current_value", &n.value_label, &n.value_tip),
            ] {
                let at = self.label(w, name, value.as_bytes())?;
                self.tip_full(at, &tip.main, &tip.delayed);
            }
            if let Some(icon) = self.widgets.icon(w, c"income_indicator")? {
                self.widgets.scripted(icon.0, n.income_frame.is_some())?;
                if let Some(frame) = n.income_frame {
                    self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                    self.tip_full(icon.0, &n.indicator_tip.main, &n.indicator_tip.delayed);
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
                self.tip_full(icon.0, &n.mission_tip.main, &n.mission_tip.delayed);
            }
            if let Some(button) = self.widgets.button(w, c"send_merchant")? {
                self.caption(button, &n.send_label)?;
                self.tip(button.0, &n.send_tip);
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
                        self.tip_full(button.0, &choice.tooltip, delayed);
                    }
                }
            }
        }
        Ok(())
    }
}
