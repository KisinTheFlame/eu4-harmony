use super::*;

impl Pass<'_> {
    pub(super) fn economic_tips(&mut self, province: usize, goods: usize) -> Result<()> {
        // The headings are text boxes even where their values sit next to
        // sprites. Looking them up as icons can return a shared stand-in.
        for (root, name, field) in [
            (province, c"tax", TaxIncome),
            (province, c"production", ProductionIncome),
            (province, c"total", TotalIncome),
            (province, c"tradepower", TradePower),
            (province, c"tradevalue", TradeValue),
            (province, c"goodsproduced", Produced),
            (goods, c"tradegoods_name", GoodDescription),
            (goods, c"tradegoods_base_price", BasePrice),
            (goods, c"tradegoods_current_price", MarketPrice),
            (goods, c"tradegoods_production", GoodsProduction),
        ] {
            if root != 0 {
                if let Some(label) = self.w.label(root, name)? {
                    self.button_tip(label.0, field);
                }
            }
        }
        for (root, name, field) in [
            (province, c"tax_base_icon", Tax),
            (province, c"prod_base_icon", Production),
            (province, c"mp_base_icon", Manpower),
            (province, c"development_icon", Development),
            (province, c"improve_icon", ImproveCost),
            (province, c"resource_price_gold", ResourcePrice),
            (province, c"latent_resource_icon", LatentGoods),
            (province, c"hidden_latent_resource_icon", LatentGoods),
            (goods, c"tradegoods_base_price_value_gold", BasePrice),
            (goods, c"tradegoods_current_price_value_gold", MarketPrice),
        ] {
            if root == 0 {
                continue;
            }
            let Some(icon) = self.w.icon(root, name)? else { continue };
            if self.w.m.ptr(icon.0)? == self.w.m.at(classes::ICON) && self.w.m.u8(icon.0 + GuiElement::VISIBLE)? != 0 {
                self.button_tip(icon.0, field);
            }
        }
        if let Some(button) = self.w.button(province, c"tradenode_button")? {
            self.button_tip(button.0, NodeName);
        }
        if self.page.overview.trade_leader.is_some() {
            if let Some(button) = self.w.button(province, c"trade_shield")? {
                self.button_tip(button.0, TradeLeader);
            }
        }
        Ok(())
    }
}
