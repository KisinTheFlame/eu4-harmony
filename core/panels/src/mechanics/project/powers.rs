use super::*;
use eu4_harmony_core_domain::ConfirmPrompt;
use eu4_harmony_core_native::objects::GuiButton;

fn prompt(actor: Tag, row: &Row) -> Option<Intent> {
    let command = row.choice.command.clone()?;
    let prompt = ConfirmPrompt { title: row.value.clone(), body: row.detail.clone() };
    Some(Intent::Prompt(actor, command, prompt))
}

impl Mechanic<'_, '_> {
    pub(super) fn powers(&mut self, p: &Page) -> Result<()> {
        let tip = |name| field(&p.tips, name);
        match p.window {
            Window::GreatPowers => {
                for (name, key) in [
                    (c"great_power_rank_sort", Field::Rank),
                    (c"great_power_name_sort", Field::Name),
                    (c"great_power_rating_sort", Field::Rating),
                    (c"great_power_development_sort", Field::Development),
                    (c"great_power_tech_cost_sort", Field::Tech),
                ] {
                    self.image(IconNode::new(name, tip(key)))?;
                }
                self.field(LabelNode::new(c"great_power_name_label", None, tip(Field::Name)))?;
                self.entries(p, Group::Hegemons, ListSpec::overlap(c"hegemons"), b"hegemony_entry")?;
                let template = if p.rows.iter().any(|r| r.group == Group::Hegemons) { b"gp_entry".as_slice() } else { b"gp_entry_old" };
                self.entries(p, Group::Ranking, ListSpec::list(b"gp_list"), template)?;
            }
            Window::Natives => {
                if let Some(development) = p.rows.iter().find(|r| r.group == Group::TribalDevelopment) {
                    if let Some(mut migration) = self.subwindow(b"migration", Some(true))? {
                        migration.powers_row(development)?;
                    }
                }
                if let Some(mut advances) = self.subwindow(b"federation_advancement", None)? {
                    advances.image(shown(c"unified_federation_icon", p.unified, TipSpec::Empty))?;
                    advances.image(shown(c"advancement_icon", !p.unified, TipSpec::Empty))?;
                    for (name, show) in [(c"unified_federation_text", p.unified), (c"advancements", !p.unified)] {
                        advances.field(LabelNode::new(name, None, TipSpec::Empty).show(Visibility::Scripted(show)))?;
                    }
                    let w = advances.widgets();
                    let grid = w.grid(advances.window().addr(), b"gridbox")?;
                    if grid != 0 {
                        w.scripted(grid, !p.unified)?;
                        advances.entries(p, Group::Advancements, ListSpec::grid(b"gridbox").replace_native(), b"federation_advancement_entry")?;
                    }
                }
                if let Some(mut fed) = self.subwindow(b"federation", None)? {
                    let absent = p.ruler.is_none();
                    for (name, show) in [(c"unified_federation_text", p.unified), (c"no_federation_text", absent && !p.unified), (c"federation", absent)] {
                        fed.field(LabelNode::new(name, None, TipSpec::Empty).show(Visibility::Scripted(show)))?;
                    }
                    fed.entries(p, Group::Federation, ListSpec::overlap(c"federation_members_box"), b"CoreShieldItem")?;
                    fed.label_tip(c"federation_name", &p.title, &p.breakdown)?;
                    let frame = if absent { 1 } else { i32::from(p.cohesion) };
                    fed.image(shown(c"cohesion_progress", !absent, tip(Field::Cohesion)).frame(Some(frame)))?;
                    fed.image(shown(c"cohesion_progress_frame", !absent, tip(Field::Cohesion)))?;
                    fed.button(shield(c"federation_leader", p.ruler, tip(Field::Ruler)))?;
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    pub(super) fn powers_row(&mut self, row: &Row) -> Result<()> {
        let help = &row.choice;
        let tip = |name| field(&row.tips, name);
        match row.group {
            Group::TribalDevelopment => {
                let help = tip(Field::Development);
                self.field(LabelNode::new(c"development_label", None, help))?;
                self.label_tip(c"adm_dev", &row.name, help)?;
                self.label_tip(c"dip_dev", &row.value, help)?;
                self.label_tip(c"mil_dev", &row.detail, help)?;
            }
            Group::Hegemons => {
                let intent = prompt(self.actor(), row);
                self.button(ButtonNode::new(c"button", click(intent.clone()), help).sprite(row.sprite.as_bytes()).show(Visibility::Scripted(true)))?;
                let binding = intent.map_or(Click::Inactive, Click::Bound);
                let node = ButtonNode::new(c"shield", binding, help).shield(Some(row.country.unwrap_or(Tag::NONE)), false).keep_receiver();
                self.paint_button(node, |w, shield| w.set(shield.0, GuiButton::SET_LEFT_CLICK, &[shield.0, usize::from(help.command.is_some())]))?;
                let active = row.country.is_some();
                for name in [c"progress", c"progress_bg", c"progress_frame"] {
                    // The frame can receive a hit without supplying a tooltip.
                    let hover = (active && name != c"progress_frame").then(|| tip(Field::Influence));
                    let frame = (name == c"progress").then_some(if active { i32::from(row.progress) } else { 1 });
                    self.image(IconNode::new(name, hover).show(Visibility::Scripted(active)).frame(frame))?;
                }
            }
            Group::Advancements => {
                self.paint(IconNode::new(c"icon", help).sprite(row.sprite.as_bytes()), |w, icon| {
                    w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])
                })?;
                self.button(ButtonNode::new(c"button", click(prompt(self.actor(), row)), help))?;
            }
            Group::Ranking => {
                self.button(shield(c"shield", row.country, help))?;
                self.label_tip(c"name", &row.name, help)?;
                self.label_tip(c"rank", &row.rank, tip(Field::Rank))?;
                self.label_tip(c"rating", &row.value, tip(Field::Rating))?;
                self.label_tip(c"development", &row.detail, tip(Field::Development))?;
                self.label_tip(c"tech", &row.tech, tip(Field::Tech))?;
            }
            Group::Federation => {
                self.button(shield(c"CoreShieldButton", row.country, &row.name))?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
