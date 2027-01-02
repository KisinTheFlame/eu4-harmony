use super::{pages::field, *};
use Visibility::*;

impl View<'_, '_> {
    fn indicators(&mut self, advisor: Option<&data::Advisor>, seat: &data::Seat) -> Result<()> {
        let religion = advisor.map_or(&seat.religion, |a| &a.religion);
        let culture = advisor.map_or(&seat.culture, |a| &a.culture);
        self.icon(c"advisor_indicator_religion", Some(1), religion)?;
        self.icon(c"advisor_indicator_religion_icon", advisor.map(|a| a.religion_frame), religion)?;
        self.icon(c"advisor_indicator_culture", Some(advisor.map_or(1, |a| a.culture_frame)), culture)
    }

    fn seated(&mut self, c: &data::Court, seat: usize) -> Result<()> {
        let a = c.advisors.iter().find(|a| a.seat == seat && a.hire.is_none());
        let tips = &c.seats[seat];
        let empty = GameText::empty();
        let none = data::Tip::default();
        self.indicators(a, tips)?;
        self.label_tip(c"advisor_name", a.map_or(&c.no_advisor, |a| &a.name), a.map_or(&tips.name, |a| &a.name_tip))?;
        self.label_tip(c"advisor_ability_skill", a.map_or(&empty, |a| &a.skill), a.map_or(&none, |a| &a.skill_tip))?;
        self.label_tip(c"advisor_cost", a.map_or(&empty, |a| &a.salary), a.map_or(&none, |a| &a.salary_tip))?;
        self.label_tip(c"advisor_activefor", a.map_or(&empty, |a| &a.age), a.map_or(&none, |a| &a.age_tip))?;
        self.label(c"power", &tips.power)?;
        self.label_tip(c"ability_skill", &tips.monthly, &tips.gain)?;
        self.icon(c"power_progress", Some(tips.progress_frame), &tips.progress)?;

        let sprite = [&b"GFX_icon_powers_administrative"[..], b"GFX_icon_powers_diplomatic", b"GFX_icon_powers_military"][seat];
        self.image(IconNode::new(c"advisor_skill_icon", TipSpec::Empty).sprite(sprite))?;
        let modifiers = a.map_or(&[][..], |a| &*a.modifiers);
        self.list(b"advisor_modifier_listbox", b"advisor_modifier_item", 0..modifiers.len(), |row, i| {
            let item = &modifiers[i];
            let title = a.map(|a| &a.title);
            row.label_tip(c"advisor_desc", &item.text, title)?;
            row.image(IconNode::new(c"advisor_modifier_icon", title).texture(Some(item.texture.as_bytes())))?;
            Ok(())
        })?;
        self.action(c"advisor_sack", a.and_then(|a| a.fire.as_ref()))?;
        self.action(c"advisor_promote", a.and_then(|a| a.promote.as_ref()))?;
        let sprite = a.map_or(&b"GFX_advisor_noAdvisorType"[..], |a| a.sprite.as_bytes());
        let button = ButtonNode::local(c"advisor_button", Local::Toggle(Menu::Pool(seat)), a.map_or(&tips.button, |a| &a.button_tip));
        self.button(button.sprite(sprite))?;
        Ok(())
    }

    pub(super) fn court(&mut self, c: &data::Court, menu: Subpanel<Menu>) -> Result<()> {
        let empty = GameText::empty();
        let support = if c.support_dlc && c.support.is_none() { Element(false) } else { Scripted(c.support.is_some()) };
        for (name, action, visibility) in [
            (c"abdicate_ruler_button", &c.succession[0], SlideDeferred(c.succession[0].is_some())),
            (c"disinherit_button", &c.succession[1], Scripted(c.succession[1].is_some())),
            (c"assign_heir_button", &c.succession[2], Scripted(c.succession[2].is_some())),
            (c"extend_regency_button", &c.extend, SlideDeferred(c.extend.is_some())),
            (c"support_heir_button", &c.support, support),
        ] {
            let mut button = ButtonNode::action(name, action.as_ref()).show(visibility);
            button.require_visible = true;
            self.button(button)?;
        }
        for (key, show) in [(c"heir_banner_green", c.heir_banner), (c"queen_banner_green", c.consort_banner)] {
            self.image(IconNode::new(key, TipSpec::Empty).show(Element(show)))?;
        }
        self.optional_label(c"election_info", (!c.election.is_empty()).then_some(&c.election), TipSpec::Empty)?;
        for (i, member) in c.family.iter().enumerate() {
            let allowed = match i {
                0 => true,
                1 => c.heir_banner,
                _ => c.consort_banner,
            };
            let p = member.as_ref().filter(|_| allowed);
            let prefix = ["monarch", "monarch_heir", "monarch_queen"][i];
            let tip = &c.family_tips[i];
            let none = data::Tip::default();
            self.icon([c"monarch_gender", c"heir_gender", c"queen_gender"][i], p.map(|p| 2 - i32::from(p.female)), tip)?;
            if i != 0 {
                let crown = if i == 1 { c.heir_crown } else { c.consort_crown };
                self.icon(&field(&format!("{prefix}_crown_icon"))?, (allowed && crown).then_some(1), tip)?;
            }
            let name_key = [c"monarch_title", c"monarch_heir_name", c"monarch_queen_name"][i];
            self.optional_label(name_key, allowed.then(|| p.map_or(&c.absent[i], |p| &p.name)), tip)?;
            self.optional_label([c"monarch_ruler_age", c"monarch_heir_age", c"monarch_queen_age"][i], p.map(|p| &p.age), tip)?;
            if i == 1 {
                self.optional_label(c"monarch_heir_claim", p.filter(|_| c.show_claim).map(|p| &p.claim), tip)?;
            }
            for (skill, key) in ["adm", "dip", "mil"].iter().enumerate() {
                let value = p.map(|p| &p.skills[skill]);
                let details = p.map_or(&none, |p| &p.skill_tips[skill]);
                self.optional_label(&field(&format!("{prefix}_{key}_value"))?, value, details)?;
                self.icon(&field(&format!("{prefix}_{key}_icon"))?, p.map(|_| 1), details)?;
            }
            let traits = p.map_or(&[][..], |p| &*p.traits);
            let list = format!("monarch_{}_personality_list", ["ruler", "heir", "queen"][i]);

            let rows = (0..traits.len()).map(|i| RowSpec::new(i, b"countrycourtview_personalityitem"));
            self.rows(ListSpec::list(list.as_bytes()).visible(allowed), rows, |row, i| {
                let t = &traits[i];
                let ready = t.progress.is_none();
                row.image(IconNode::new(c"personality_icon", ready.then_some(&t.tip)).texture(ready.then_some(t.texture.as_bytes())).show(Scripted(ready)))?;
                let pending = |key| IconNode::new(key, t.progress.map(|_| &t.tip)).show(Scripted(!ready));
                row.paint(pending(c"no_personality_icon"), |w, icon| match t.progress {
                    Some(progress) => pie::personality_chart(w, icon, progress),
                    None => Ok(()),
                })?;
                row.image(pending(c"no_personality_overlay"))?;
                row.window_tip(&t.tip);
                Ok(())
            })?;
        }
        for (i, name) in [c"national_focus_ADM", c"national_focus_DIP", c"national_focus_MIL"].into_iter().enumerate() {
            self.button(ButtonNode::action(name, Some(&c.focus[i])).frame(if i as i32 == c.current_focus { 2 } else { 1 }))?;
        }
        self.list(b"abilities_listbox", b"countrycourtview_abilitylistitem", 0..3, |row, seat| row.seated(c, seat))?;
        let open = matches!(menu.current(), Some(Menu::Pool(_)));
        let Some(mut pool) = self.subwindow(b"court_select", Some(open))? else { return Ok(()) };
        let Some(Menu::Pool(seat)) = menu.current() else { return Ok(()) };
        pool.local(c"back_button", Local::Close, TipSpec::Empty)?;
        let offers: Vec<_> = c.advisors.iter().filter(|a| a.seat == seat).filter_map(|a| Some((a, a.hire.as_ref()?))).collect();
        pool.field(LabelNode::new(c"no_advisors_label", None, TipSpec::Empty).show(Element(offers.is_empty())))?;
        pool.list(b"court_select_slider", b"advisor_selection_entry", offers.iter().map(|(a, _)| a.id as usize), |row, i| {
            let (a, hire) = offers[i];
            row.indicators(Some(a), &c.seats[seat])?;
            row.window_tip(hire.tip());
            row.label_tip(c"name", &a.name, &a.name_tip)?;
            row.label_tip(c"skill_value", &a.skill, &a.skill_tip)?;
            row.label_tip(c"effect", &a.effect, &a.effect_tip)?;
            for (key, value) in
                [(c"title", &empty), (c"value", &a.salary), (c"purchase_cost", &a.price), (c"desc", &a.age), (c"home", &a.home), (c"purchase", &c.purchase)]
            {
                row.label_tip(key, value, hire.tip())?;
            }

            row.image(IconNode::new(c"effect_icon", &a.effect_tip).texture(Some(a.texture.as_bytes())))?;
            row.image(IconNode::new(c"banner", hire.tip()))?;
            for (i, icon) in [c"skill_icon_ADM", c"skill_icon_DIP", c"skill_icon_MIL"].into_iter().enumerate() {
                row.icon(icon, (i == seat).then_some(1), &a.skill_tip)?;
            }
            row.button(ButtonNode::action(c"advisor_button", Some(hire)).sprite(a.sprite.as_bytes()))?;
            row.action(c"dismiss_button", a.fire.as_ref())
        })
    }
}
