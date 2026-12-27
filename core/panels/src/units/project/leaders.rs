use super::*;

impl View<'_, '_> {
    pub(super) fn leader_icons(&mut self, leader: Option<&Commander>, row: bool) -> Result<()> {
        let show = |v| if row { RowScripted(v) } else { Scripted(v) };
        self.image(IconNode::new(c"leader_types", leader.map(|l| &l.kind_tip)).show(show(leader.is_some())).frame(leader.map(|l| l.frame)))?;
        let personality = leader.and_then(|l| l.personality.as_ref());
        self.image(
            IconNode::new(c"leader_personality", personality.map(|p| &p.tip))
                .show(show(personality.is_some()))
                .texture(personality.map(|p| p.texture.as_bytes())),
        )?;
        Ok(())
    }
    fn assign(&mut self, key: &CStr, page: &Snapshot, id: u64, unassigned: bool) -> Result<()> {
        let choice = page.actions.iter().find(|c| matches!(c.action,Action::Assign{leader,..} if leader==id));
        let intent = if let Some(cmd) = choice.and_then(|c| c.command.as_ref()) {
            if let Some(prompt) = choice.and_then(|c| c.confirm.as_ref()) {
                Intent::Prompt(self.actor(), cmd.clone(), prompt.clone())
            } else {
                Intent::Assign(self.actor(), cmd.clone())
            }
        } else if id == 0 {
            Intent::Local(Local::CloseLeaders)
        } else {
            Intent::Local(Local::Ignore)
        };

        self.paint_button(ButtonNode::local(key, intent, choice.filter(|_| id != 0).map(help)), |w, b| {
            if unassigned {
                sprite(w, b.0, b"GFX_unitPanel_assign_leader_entry_bg_green")?;
            }
            Ok(())
        })
        .map(drop)
    }
    pub(super) fn leaders(&mut self, page: &Snapshot, selection: &Selection) -> Result<()> {
        let [card] = &*page.cards else { return Ok(()) };
        let naval = card.id.kind == MapUnitKind::Navy;
        self.sprite_icon(c"regiment_bg", &card.display.leaders_bg)?;

        self.local(c"back_button", Local::CloseLeaders, TipSpec::Empty)?;
        self.assign(c"noleader_button", page, 0, false)?;
        for ((key, icon, skill), tip) in [
            (c"sort_button_fire", c"fire_icon", Skill::Fire),
            (c"sort_button_shock", c"shock_icon", Skill::Shock),
            (c"sort_button_maneuver", c"maneuver_icon", Skill::Maneuver),
            (c"sort_button_siege", c"siege_icon", Skill::Siege),
        ]
        .into_iter()
        .zip(&page.headers)
        {
            self.local_tip(key, Some(Local::Sort(skill)), tip)?;

            self.image(IconNode::new(icon, tip))?;
        }
        let can = |index| page.actions.iter().any(|v| v.action == Action::Recruit(index) && v.command.is_some());
        let consort = can(6) && !can(4);
        for (index, name) in [
            c"recruit_general",
            c"recruit_admiral",
            c"recruit_conquistador",
            c"recruit_explorer",
            c"convert_ruler_to_general",
            c"convert_heir_to_general",
            c"convert_consort_to_general",
        ]
        .into_iter()
        .enumerate()
        {
            let show = match index {
                1 | 3 => naval,
                4 => !naval && !consort,
                6 => !naval && consort,
                _ => !naval,
            };

            let choice = page.actions.iter().find(|v| v.action == Action::Recruit(index));
            let enabled = choice.is_some_and(|v| v.enabled && v.command.is_some());
            let intent = if show && enabled {
                let request = panels::map_prompts::leader::Request::new(index, Some(card.id)).ok_or("invalid leader choice for unit")?;
                Some(Intent::Recruit(self.actor(), request))
            } else {
                None
            };
            self.button(
                ButtonNode::new(name, click(enabled, intent), choice.map(help))
                    .show(if index >= 4 { Scripted(show) } else { Element(show) })
                    .hidden(HiddenEnablement::Sync(choice.is_some_and(|c| c.enabled))),
            )?;
        }
        let leaders = selection.sorted(&page.leaders);
        self.list(b"leaderlist", b"leader_entry", leaders.iter().map(|l| ((l.id << 1) | u64::from(l.unassigned)) as usize), |v, i| {
            let l = leaders[i];
            let Some(choice) = page.actions.iter().find(|c| matches!(c.action,Action::Assign{leader,..} if leader==l.id)) else { return Ok(()) };

            v.field(LabelNode::new(c"leader_name", Some(l.name.as_bytes()), help(choice)).row())?;
            v.leader_icons(Some(l), true)?;
            for (key, frame) in [
                (c"leader_fire", l.fire + 1),
                (c"leader_shock", l.shock + 1),
                (c"leader_maneuever", l.maneuver + 1),
                (c"leader_siege", l.siege + 1),
                (c"leader_gender", if l.female { 1 } else { 2 }),
            ] {
                v.image(IconNode::new(key, help(choice)).frame(Some(frame)))?;
            }
            v.image(IconNode::new(c"leader_drill", l.drilling.as_ref()).show(RowScripted(l.drilling.is_some())))?;
            v.assign(c"leader_entry_button", page, l.id, l.unassigned)
        })
    }
}
