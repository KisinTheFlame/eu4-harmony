use super::{panels::widgets::FrameTarget, Local, Paint, Row, Sort};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_world::domain::foreign::Trade;
impl Paint<'_> {
    pub(super) fn trade(&mut self, root: usize, t: &Trade) -> Result<()> {
        for (name, value) in [
            (c"trade_efficiency_value", &t.efficiency),
            (c"trade_range_value", &t.range),
            (c"trade_steering_value", &t.steering),
            (c"global_trade_power_value", &t.global),
            (c"mercantilism_value", &t.mercantilism),
            (c"trade_income_from_trade_value", &t.income),
            (c"trade_our_embargoes_efficiency_value", &t.embargo),
            (c"privateer_value", &t.privateer),
            (c"inland_merchant_value", &t.inland),
            (c"global_tradegoods_value", &t.goods),
        ] {
            let at = self.label(root, name, value.as_bytes())?;
            self.tip(at, value);
        }
        if let Some(home) = t.nodes.iter().find(|n| n.home) {
            let at = self.label(root, c"trade_node_label", home.name.as_bytes())?;
            self.tip(at, &home.summary);
        }
        self.choice(root, c"promote_mercantilism", &t.promote)?;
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
                Sort::Available => b.collect.command.is_some().cmp(&a.collect.command.is_some()),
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
            let at = self.label(w, c"location", n.name.as_bytes())?;
            self.tip(at, &n.summary);
            for (name, value) in
                [(c"income", &n.income_label), (c"total_power", &n.total_label), (c"current_power", &n.power_label), (c"current_value", &n.value_label)]
            {
                let at = self.label(w, name, value.as_bytes())?;
                self.tip(at, &n.summary);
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
                self.tip(icon.0, &n.name);
            }
            self.button(w, c"send_merchant", Local::Merchant(Some(n.location)))?;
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
            for (list, choice) in [(b"office_list".as_slice(), &node.collect), (b"transit_list", &node.transfer)] {
                for row in self.rows(window, list, b"envoy_item", std::iter::once(Row::Node(node.location)))? {
                    if let Some(button) = self.widgets.button(row, c"item")? {
                        self.caption(button, &node.name)?;
                        self.order(button, choice)?;
                    }
                }
            }
        }
        Ok(())
    }
}
