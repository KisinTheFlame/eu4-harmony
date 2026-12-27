use super::*;
impl Pass<'_, '_> {
    pub(super) fn trade(&mut self, root: usize, host: &mut Display) -> Result<()> {
        if self.page.trade_company_node {
            self.companies(root)?;
        }
        self.local(root, c"closebutton", Local::Close)?;
        self.local(root, c"close_button", Local::Close)?;
        self.values(
            root,
            &[
                (c"tradenode_label", Name),
                (c"incoming_value", Incoming),
                (c"local_value", Field::Local),
                (c"outgoing_value", Outgoing),
                (c"total_value", Total),
                (c"piracy_value", Privateering),
                (c"light_ships_in_node_value", Ships),
            ],
        )?;
        for (name, column) in [
            (c"sort_name", Column::Name),
            (c"sort_trader", Column::Merchant),
            (c"sort_income", Column::Income),
            (c"sort_income_indicator", Column::Indicator),
            (c"sort_income_modifier", Column::IncomeModifier),
            (c"sort_max_tp_modifier", Column::PowerModifier),
            (c"sort_ships", Column::Ships),
            (c"sort_province", Column::Province),
            (c"sort_current_power", Column::Power),
        ] {
            self.local(root, name, Local::Sort(column))?;
        }
        self.charts(root)?;
        let rows = host.local.sorted(&self.page.countries);
        let keys = rows.iter().map(|r| r.tag.0).collect::<Vec<_>>();
        self.list(root, b"power_list", b"trade_power_item", &keys, |pass, at, i| {
            let r = rows[i];
            pass.diplomatic_shield(at, c"shield", r.tag)?;
            pass.scope.button(ButtonNode::new(c"shield", Click::Inactive, &r.name))?;
            pass.scope.label(c"country", &r.name)?;
            let mission = if !r.merchant {
                1
            } else if r.indicator == 1 {
                2
            } else {
                3
            };
            for (name, frame) in [(c"trader_mission", mission), (c"income_indicator", i32::from(r.indicator))] {
                pass.scope.image(IconNode::new(name, TipSpec::Empty).frame(Some(frame)))?;
            }
            for (name, n) in [(c"income_modifier", r.income_modifier), (c"competition_modifier", r.power_modifier)] {
                pass.label(at, name, format!("{}%", trade_decimal(n.saturating_mul(100), 1)).as_bytes())?;
            }
            let income_digits = if r.indicator == 1 {
                if r.income >= 100_000 {
                    0
                } else if r.income >= 10_000 {
                    1
                } else {
                    2
                }
            } else if r.indicator == 2 {
                2
            } else {
                1
            };
            pass.label(at, c"income", trade_decimal(r.income, income_digits).as_bytes())?;
            for (name, n) in [(c"ship_power", r.ships), (c"province_power", r.province), (c"current_power", r.power)] {
                pass.label(at, name, trade_decimal(n, 1).as_bytes())?;
            }

            Ok(())
        })?;
        self.w.m.write(self.live.owner + PICKING_MERCHANT, &[u8::from(!host.local.picking_merchant.is_closed())])?;
        if let Some(collect) = host.local.picking_merchant.current() {
            let merchants = if collect { &self.page.trade_details.collect_merchants } else { &self.page.trade_details.transfer_merchants };
            let envoy_keys = merchants
                .iter()
                .enumerate()
                .map(|(idx, mc)| {
                    let envoy = match mc.action {
                        Action::ReassignMerchant { envoy, .. } => envoy as u32,
                        _ => idx as u32,
                    };
                    (u64::from(envoy) << 1) | 1
                })
                .collect::<Vec<_>>();
            self.list(root, b"envoy_list", b"envoy_item", &envoy_keys, |pass, _, i| {
                let mc = &merchants[i];
                let choice = pass.page.choices.iter().find(|c| c.action == mc.action);
                let command = choice.filter(|_| mc.enabled).and_then(|c| c.command.as_ref());
                let click = Click::Action { enabled: command.is_some(), intent: command.map_or(Intent::Disabled, |cmd| Intent::ReassignMerchant(cmd.clone())) };
                let node = ButtonNode::new(c"item", click, choice.map(|c| (&c.tip, &c.delayed)));
                pass.scope.paint_button(node, |w, b| caption(w, b.0, mc.caption.as_bytes()))?;
                Ok(())
            })?;
        } else {
            let envoy_keys = (0..self.page.trade_details.envoy_actions.len() as u64).map(|i| i << 1).collect::<Vec<_>>();
            self.list(root, b"envoy_list", b"envoy_item", &envoy_keys, |pass, _, i| {
                let opt = &pass.page.trade_details.envoy_actions[i];
                let fallback = if opt.enabled && matches!(opt.action, Action::Collect | Action::Transfer) {
                    Intent::Local(Local::PickMerchant(opt.action == Action::Collect))
                } else {
                    Intent::Disabled
                };
                let node = choice_node(pass.page, c"item", opt.action)?.with_enablement(opt.enabled, fallback);
                pass.scope.paint_button(node, |w, b| caption(w, b.0, opt.caption.as_bytes()))?;
                Ok(())
            })?;
        }
        let policy_keys = self.page.trade_details.policies.iter().map(|p| p.index as u64).collect::<Vec<_>>();
        self.list(root, b"policy_list", b"policy_list_item", &policy_keys, |pass, _, i| {
            let policy = &pass.page.trade_details.policies[i];
            let node = choice_node(pass.page, c"button", Action::Policy(policy.index))?
                .with_enablement(policy.enabled, Intent::Disabled)
                .frame(if policy.active { 1 } else { 2 });
            pass.scope.paint_button(node, |w, b| {
                if !policy.sprite.is_empty() {
                    geography::sprite_if_changed(w, b.0, policy.sprite.as_bytes())?;
                }
                Ok(())
            })?;
            Ok(())
        })?;
        self.trade_details(root, host)
    }
}
fn trade_decimal(value: i32, precision: usize) -> String {
    let absolute = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    let whole = absolute / 1000;
    if precision == 0 {
        return format!("{sign}{whole}");
    }
    let fraction = absolute % 1000 / 10u32.pow(3 - precision as u32);
    format!("{sign}{whole}.{fraction:0precision$}")
}
