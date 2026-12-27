use super::*;
use eu4_harmony_core_native::objects::GuiButton;
use eu4_harmony_core_world::domain::ConfirmPrompt;

impl Pass<'_> {
    fn prompt_choice(&mut self, button: usize, row: &Row) {
        self.tips.tip(button, &row.choice);
        if let Some(command) = &row.choice.command {
            let prompt = ConfirmPrompt { title: row.value.clone(), body: row.detail.clone() };
            self.wanted.insert(DisplayedObjectId::from_addr(button), Intent::Prompt(self.actor, command.clone(), prompt));
        }
    }

    pub(super) fn powers(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let empty = GameText::empty();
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
                    if let Some(icon) = self.w.icon(root, name)? {
                        self.tips.tip(icon.0, tip(key));
                    }
                }
                if let Some(label) = self.w.label(root, c"great_power_name_label")? {
                    self.tips.tip(label.0, tip(Field::Name));
                }
                self.overlap(h, root, p, Group::Hegemons, c"hegemons", b"hegemony_entry")?;
                let template = if p.rows.iter().any(|r| r.group == Group::Hegemons) { b"gp_entry".as_slice() } else { b"gp_entry_old" };
                self.list(h, root, p, Group::Ranking, b"gp_list", template)?;
            }
            Window::Natives => {
                let migration = self.w.subwindow(root, b"migration")?;
                if migration != 0 {
                    if let Some(development) = p.rows.iter().find(|r| r.group == Group::TribalDevelopment) {
                        self.w.window(migration, true)?;
                        self.powers_row(migration, development)?;
                    }
                }
                let advances = self.w.subwindow(root, b"federation_advancement")?;
                if advances != 0 {
                    self.icon(advances, c"unified_federation_icon", p.unified, &empty)?;
                    self.icon(advances, c"advancement_icon", !p.unified, &empty)?;
                    for (name, show) in [(c"unified_federation_text", p.unified), (c"advancements", !p.unified)] {
                        if let Some(label) = self.w.label(advances, name)? {
                            self.w.scripted(label.0, show)?;
                        }
                    }
                    let grid = self.w.grid(advances, b"gridbox")?;
                    if grid != 0 {
                        self.w.scripted(grid, !p.unified)?;
                        self.grid(h, advances, b"gridbox", b"federation_advancement_entry", p.rows.iter().filter(|r| r.group == Group::Advancements))?;
                    }
                }
                let fed = self.w.subwindow(root, b"federation")?;
                if fed != 0 {
                    let absent = p.ruler.is_none();
                    for (name, show) in [(c"unified_federation_text", p.unified), (c"no_federation_text", absent && !p.unified), (c"federation", absent)] {
                        if let Some(label) = self.w.label(fed, name)? {
                            self.w.scripted(label.0, show)?;
                        }
                    }
                    self.overlap(h, fed, p, Group::Federation, c"federation_members_box", b"CoreShieldItem")?;
                    self.label(fed, c"federation_name", &p.title, &p.breakdown)?;
                    self.icon(fed, c"cohesion_progress", p.ruler.is_some(), tip(Field::Cohesion))?;
                    if let Some(bar) = self.w.icon(fed, c"cohesion_progress")? {
                        self.w.frame(FrameTarget::Icon(bar), if p.ruler.is_some() { i32::from(p.cohesion) } else { 1 })?;
                    }
                    self.icon(fed, c"cohesion_progress_frame", p.ruler.is_some(), tip(Field::Cohesion))?;
                    self.shield(fed, c"federation_leader", p.ruler, tip(Field::Ruler))?;
                }
            }
            _ => unreachable!(),
        }

        Ok(())
    }
    pub(super) fn powers_row(&mut self, root: usize, row: &Row) -> Result<()> {
        let help = &row.choice;
        let tip = |name| field(&row.tips, name);
        match row.group {
            Group::TribalDevelopment => {
                let help = tip(Field::Development);
                if let Some(label) = self.w.label(root, c"development_label")? {
                    self.tips.tip(label.0, help);
                }
                self.label(root, c"adm_dev", &row.name, help)?;
                self.label(root, c"dip_dev", &row.value, help)?;
                self.label(root, c"mil_dev", &row.detail, help)?;
            }
            Group::Hegemons => {
                if let Some(button) = self.w.button(root, c"button")? {
                    sprite(self.w, button.0, &row.sprite)?;
                    self.w.scripted(button.0, true)?;
                    self.w.enabled(button, help.command.is_some())?;
                    self.prompt_choice(button.0, row);
                }
                if let Some(shield) = self.w.button(root, c"shield")? {
                    self.w.country_shield(self.idler, shield, row.country.unwrap_or(Tag::NONE), false)?;
                    self.w.set(shield.0, GuiButton::SET_LEFT_CLICK, &[shield.0, usize::from(help.command.is_some())])?;
                    self.prompt_choice(shield.0, row);
                }
                let active = row.country.is_some();
                for name in [c"progress", c"progress_bg", c"progress_frame"] {
                    if let Some(icon) = self.w.icon(root, name)? {
                        self.w.scripted(icon.0, active)?;
                        if name == c"progress" {
                            self.w.frame(FrameTarget::Icon(icon), if active { i32::from(row.progress) } else { 1 })?;
                        }
                        // The frame can be the hit without supplying a tooltip.
                        if active && name != c"progress_frame" {
                            self.tips.tip(icon.0, tip(Field::Influence));
                        }
                    }
                }
            }
            Group::Advancements => {
                if let Some(icon) = self.w.icon(root, c"icon")? {
                    sprite(self.w, icon.0, &row.sprite)?;
                    self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])?;
                    self.tips.tip(icon.0, help);
                }
                if let Some(button) = self.w.button(root, c"button")? {
                    self.w.enabled(button, help.command.is_some())?;
                    self.prompt_choice(button.0, row);
                }
            }
            Group::Ranking => {
                self.shield(root, c"shield", row.country, help)?;
                self.label(root, c"name", &row.name, help)?;
                self.label(root, c"rank", &row.rank, tip(Field::Rank))?;
                self.label(root, c"rating", &row.value, tip(Field::Rating))?;
                self.label(root, c"development", &row.detail, tip(Field::Development))?;
                self.label(root, c"tech", &row.tech, tip(Field::Tech))?;
            }
            Group::Federation => self.shield(root, c"CoreShieldButton", row.country, &row.name)?,

            _ => unreachable!(),
        }
        Ok(())
    }
}
