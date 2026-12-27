use super::*;
impl Pass<'_, '_> {
    pub(super) fn colony(&mut self, root: usize, host: &mut Display) -> Result<()> {
        let page = self.page;
        self.development(root)?;
        for (name, field) in [(c"tax_base_icon", Tax), (c"prod_base_icon", Production), (c"mp_base_icon", Manpower), (c"development_icon", Development)] {
            self.icon_tip(root, name, field)?;
        }
        self.local(root, c"close_button", Local::Close)?;
        self.values(root, &[(c"province_name", Name)])?;
        let settled = self.page.colony.settled;
        let colony = self.show(root, b"colonist_window", settled)?;
        self.values(colony, &[(c"culture_type", Culture), (c"growth_value", Growth), (c"growth_chance_value", Chance)])?;
        if colony != 0 {
            self.at(colony).image(IconNode::new(c"city_progress", explanation(page, Population)).progress(Some(i32::from(page.settlement_percent))))?;
        }
        self.tribal(root)?;
        let economy = self.child(root, b"economy_window")?;
        if economy != 0 {
            self.icon(economy, c"religion_icon", self.page.overview.religion > 0, Some(self.page.overview.religion))?;
            self.icon_tip(economy, c"religion_icon", Religion)?;
            self.at(economy).image(IconNode::new(c"resource_icon", explanation(page, GoodDescription)).frame(Some(page.good_frame)))?;
        }
        let natives = self.child(root, b"natives_window")?;
        self.values(natives, &[(c"natives_value", Natives), (c"aggressiveness_value", Aggression), (c"ferocity_value", Ferocity)])?;
        if natives != 0 {
            let frame = page.colony.natives_icon;
            self.at(natives).image(IconNode::new(c"natives_icon", explanation(page, NativesIcon)).frame((frame > 0).then_some(frame)))?;
            self.label_explanation(natives, c"natives_label", Natives)?;
        }
        self.natives(natives)?;
        let working = self.page.colony.progress.is_some();
        let send = self.show(root, b"send_envoy_window", !working)?;
        let recall = self.show(root, b"present_envoy_window", working)?;
        self.envoy_controls(send, recall)?;
        self.values(send, &[(c"time_value", Arrival), (c"chance_value", SettlementChance)])?;
        self.icon_tip(send, c"time_icon", Arrival)?;
        self.icon_tip(send, c"chance_icon", SettlementChance)?;
        self.minorities(root, send, host)?;
        if send != 0 {
            let show = self.page.choices.iter().any(|c| c.action == Action::Frontier);
            self.guarded(send, c"siberian_frontier", Action::Frontier, Visibility::Scripted(show))?;
        }
        self.orders(recall, &[(c"cancel_colonist", Action::RecallColonist)])
    }
}
