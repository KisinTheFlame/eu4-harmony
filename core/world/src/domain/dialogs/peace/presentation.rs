//! Copy the results of the game's treaty writers while both treaties live.
use super::*;
pub(super) struct Settlement<'a> {
    pub m: &'a Memory,
    pub ctx: &'a World,
    pub actor: Tag,
    pub draft: &'a Draft,
    pub base: usize,
    pub treaty: PeaceTreaty,
    pub war: eu4_harmony_core_native::objects::War,
}
fn out<T>(v: &mut T) -> usize {
    std::ptr::from_mut(v) as usize
}
fn input<T>(v: &T) -> usize {
    std::ptr::from_ref(v) as usize
}

impl Settlement<'_> {
    fn term_focus_province(&self, term: &Term, t: PeaceTerm) -> GResult<Option<eu4_harmony_core_domain::ProvinceId>> {
        let m = self.m;
        let prov_addr = m.call(t.vslot(m, PeaceTerm::FOCUS_PROVINCE)?, &[t.addr()])?;
        if let Some(prov) = Province::from_addr(prov_addr) {
            return Ok(u32::try_from(prov.id(m)?).ok().and_then(eu4_harmony_core_domain::ProvinceId::new));
        }
        let prov_id = m.call(t.vslot(m, PeaceTerm::FOCUS_PROVINCE_ID)?, &[t.addr()])? as i32;
        if prov_id != 0 {
            return Ok(u32::try_from(prov_id).ok().and_then(eu4_harmony_core_domain::ProvinceId::new));
        }
        let mut focus_tag = Tag(term.giver);
        if !focus_tag.valid() {
            let mut scratch = 0u64;
            let tag_ptr = m.call(t.vslot(m, PeaceTerm::FOCUS_TAG)?, &[t.addr(), out(&mut scratch)])?;
            if tag_ptr != 0 {
                focus_tag = Tag(m.u64(tag_ptr)?);
            }
        }
        if focus_tag.normal() {
            if let Some(capital) = crate::country(m, self.ctx, focus_tag).ok().and_then(|c| c.capital(m).ok().flatten()) {
                return Ok(u32::try_from(capital.id(m)?).ok().and_then(eu4_harmony_core_domain::ProvinceId::new));
            }
        }
        Ok(None)
    }

    pub(super) fn row(&self, term: Term, t: PeaceTerm, goal: i32) -> GResult<OptionRow> {
        let m = self.m;
        let at = self.treaty.addr();
        let name = t.vslot(m, PeaceTerm::NAME)?;
        let focus_province = self.term_focus_province(&term, t)?;
        let mut row = OptionRow {
            focus_province,
            category: term.category(m, t)?,
            name: text(game_string::written(m, |s| m.call(name, &[t.addr(), s, at]))?.1)?,
            enabled: t.chosen(m)? || can_allow(m, self.treaty, t)?,
            score: t.war_score_cost(m, self.treaty)?,
            term,
            ..Default::default()
        };
        let taker = Tag(m.u64(at + 0x18)?);
        let included = self.includes(taker)?;
        let mut value = 0i32;
        row.overex = m.i32(m.call(t.vslot(m, 0xe8)?, &[t.addr(), out(&mut value)])?)?;
        row.prestige = m.i32(m.call(t.vslot(m, 0xc8)?, &[t.addr(), out(&mut value), at, usize::from(self.draft.demand), usize::from(included)])?)?;
        row.dip = m.call(t.vslot(m, 0xb0)?, &[t.addr(), at])? as i32;
        let giver = Some(Tag(row.term.giver));
        let recipient = Some(Tag(row.term.taker));
        (row.first, row.second) = match row.term.kind {
            3 | 4 => {
                let p = t.province(m)?.ok_or("missing treaty province".to_owned())?;
                let mut receiver = p.owner(m)?.0;
                if row.term.kind == 3 {
                    RECEIVER.target().call(m, [at, out(&mut receiver), p.addr()])?;
                    let cores = p.cores().read(m, 32768)?;
                    row.mark = if row.term.province == goal {
                        Some(c"wargoal_icon")
                    } else if cores.contains(&self.actor) {
                        Some(c"core_button")
                    } else if p.claims().read(m, 32768)?.contains(&self.actor) {
                        Some(if crate::domain::provinces::cores::IS_PERMANENT_CLAIM.call(m, [p.addr(), self.actor.0 as usize])? as u8 != 0 {
                            c"perma_claim_button"
                        } else {
                            c"claim_button"
                        })
                    } else {
                        None
                    };
                    row.unlawful = p.hidden(m)? & 0x20 != 0
                        && Tag(m.u64(self.ctx.world.addr() + EMPEROR)?).index() != Tag(receiver).index()
                        && !cores.contains(&Tag(receiver))
                        && crate::country(m, self.ctx, Tag(receiver))?.capital_id(m)? != row.term.province
                        && p.fogged(m)? & 8 == 0;
                }
                (Some(Tag(receiver)), giver)
            }
            5 => (giver, recipient),
            15 => (None, giver),
            14 | 19 | 28 => (recipient, None),
            _ => (None, None),
        };
        let name = |tag: Option<Tag>| -> GResult<GameText> {
            match tag.filter(|t| t.normal()) {
                Some(t) => country_name(m, self.ctx, t),
                None => Ok(GameText::empty()),
            }
        };
        row.receiver = name(row.first)?;
        row.giver = name(row.second)?;
        row.desire = if self.draft.demand {
            4
        } else {
            let mut desire = 0i32;
            DESIRE.target().call(m, [at, out(&mut desire), t.addr(), 0])?;
            THRESHOLD.target().call(m, [crate::country(m, self.ctx, taker)?.addr(), out(&mut value)])?;
            if desire < value && !matches!(row.term.kind, 7 | 11) {
                3
            } else {
                1
            }
        };
        let mut args = Values::<{ 0xe0 / 8 }>::new(m);
        args.put(0x60, &t.addr().to_le_bytes())?;
        args.put(0xd8, &self.base.to_le_bytes())?;
        let mut write = |key: &CStr| native(m, ROW, args.addr(), key);
        row.tip = write(c"select")?;
        if let Some(key) = row.mark {
            row.mark_tip = write(key)?;
        }
        if row.unlawful {
            row.unlawful_tip = write(c"unlawful_territory")?;
        }
        if row.second.is_some() {
            row.second_tip = write(c"country_flag_2")?;
        }
        Ok(row)
    }

    fn includes(&self, tag: Tag) -> GResult<bool> {
        let start = self.m.ptr(self.treaty.addr() + 0x70)?;
        let end = self.m.ptr(self.treaty.addr() + 0x78)?;
        if end < start || end - start > 32768 * 8 || !(end - start).is_multiple_of(8) {
            return Err("invalid settlement participants".to_owned().into());
        }
        for address in (start..end).step_by(8) {
            if Tag(self.m.u64(address)?).index() == tag.index() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn opinion(&self, addr: usize, tag: Tag, included: bool) -> GResult<Option<i32>> {
        let m = self.m;
        let at = self.treaty.addr();
        let war = self.war.addr();
        if EXEMPT.target().call(m, [war, self.actor.0 as usize])? as u8 != 0 {
            return Ok(Some(2));
        }
        let value = if FAVOR_RULE.target().call(m, [])? as u8 != 0 {
            if !included {
                return Ok(Some(2));
            }
            if !self.draft.demand || DEMANDING.target().call(m, [at])? as u8 == 0 || COMBINED.target().call(m, [at])? as u8 == 0 {
                return Ok(None);
            }
            let mut negative = 0i32;
            let mut positive = 0i32;
            ALLY_OPINION.target().call(m, [crate::country(m, self.ctx, tag)?.addr(), war, at, out(&mut negative), out(&mut positive), 0])?;
            if negative > 0 {
                -1
            } else {
                positive
            }
        } else {
            let mut penalty = 0;
            if !included {
                let leader = m.ptr(at + 0x58)?;
                let modifiers = m.ptr(m.at(eu4_harmony_core_native::objects::campaign::globals::OPINION_MODIFIERS_GLOBAL))?;
                if leader != 0 && Tag(m.u64(leader)?).index() != Tag(m.u64(at + 0x10)?).index() && modifiers != 0 {
                    let kind = m.ptr(modifiers + 0xf50)?;
                    if kind != 0 {
                        penalty = m.i32(kind + 0x50)?;
                    }
                }
            }
            if self.draft.demand {
                let mut value = OPINION.target().call(m, [addr, 0])? as i32;
                if value == 0 {
                    value = SHARE.target().call(m, [addr, 0])? as i32;
                }
                penalty += value + TRUST.target().call(m, [addr, 0])? as i32;
            }
            penalty
        };
        Ok(match value.cmp(&0) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Less => Some(3),
            _ => Some(1),
        })
    }
    pub(super) fn affected(&self, tag: Tag, enemy: bool) -> GResult<Affected> {
        let m = self.m;
        let mut args = Values::<{ 0x148 / 8 }>::new(m);
        args.put(0x50, &tag.0.to_le_bytes())?;
        args.put(0x58, &self.base.to_le_bytes())?;
        args.put(0x140, &[u8::from(enemy)])?;
        let addr = args.addr();
        let separate = if enemy {
            let mut offer = Box::new([0u64; PeaceAction::SIZE / 8]);
            let action = offer.as_mut_ptr() as usize;
            ACTION
                .target()
                .call(m, [action, self.actor.0 as usize, tag.0 as usize, usize::from(self.draft.demand), self.treaty.addr(), self.ctx.date as u32 as usize])?;
            let check = SEPARATE.target().call(m, [action, 0, 0]);
            DiplomaticAction::from_addr(action).unwrap().destroy(m, 0)?;
            check? as u8 != 0
        } else {
            false
        };
        let enabled = enemy || tag == self.actor || self.includes(tag)?;
        let opinion = if enemy || tag == self.actor { None } else { self.opinion(addr, tag, enabled)? };
        Ok(Affected {
            enabled,
            tag,
            enemy,
            separate,
            opinion,
            shield: native(m, AFFECTED, addr, c"ShieldButton")?,
            icon: native(m, AFFECTED, addr, if enemy { c"no_peace" } else { c"Opinion_icon" })?,
        })
    }

    fn estates(&self, desc: &mut Vec<u8>, land: i32) -> GResult<()> {
        if land <= 0 {
            return Ok(());
        }
        let m = self.m;
        let country = crate::country(m, self.ctx, self.actor)?;
        let total = m.i32(country.addr() + LAND_BASE)? + land;
        for estate in country.estates().read(m, 4096)? {
            let mut amount = 0i32;
            LAND.target().call(m, [country.addr(), out(&mut amount), 1, 0, input(&-1000i32), 0x2d2d2d])?;
            amount += land;
            let mut delta = 0i32;
            LAND_DELTA.target().call(m, [country.addr(), out(&mut delta), estate.addr(), input(&amount), input(&total)])?;
            let val = game_string::written(m, |s| UNSIGNED.target().call(m, [s, input(&delta), 2, 1]))?.1;
            let kind = m.ptr(estate.addr() + 0x10)?;
            let name = game_string::written(m, |s| ESTATE.target().call(m, [input(&kind), s, self.actor.0 as usize]))?.1;
            desc.extend(game_string::localized_with(m, c"LAND_SHARE_PEACE_DEAL".as_ptr() as usize, &[(c"ESTATE", &name), (c"VAL", &val)])?);
            desc.push(b'\n');
        }
        Ok(())
    }

    pub(super) fn describe(&self, r: &mut Evaluation, land: i32, affordable: bool) -> GResult<()> {
        let m = self.m;
        let at = self.treaty.addr();
        let target = self.draft.target();
        let (taker, giver) = if self.draft.demand { (self.actor, target) } else { (target, self.actor) };
        let who = country_name(m, self.ctx, self.actor)?;
        let mut desc = game_string::unformatted(m, if r.actor_leader { "PO_WELEAD" } else { "PO_WENOTLEAD" })?;
        desc.extend(game_string::unformatted(m, if r.target_leader { "PO_THEYLEAD" } else { "PO_THEYNOTLEAD" })?);
        desc.extend(b"\n\n");
        desc.extend(game_string::written(m, |s| TREATY_TEXT.target().call(m, [at, s, taker.0 as usize, giver.0 as usize, 1, 1]))?.1);
        let dip = yellow(r.dip)?;
        let power = |cost: &[u8]| game_string::localized_with(m, c"PEACE_OFFER_POWER_COST".as_ptr() as usize, &[(c"WHO", who.as_bytes()), (c"COST", cost)]);
        if self.draft.demand && WHITE.target().call(m, [at, 0])? as u8 == 0 {
            desc.extend(b"- ");
            let cost = r.dip.to_string();
            desc.extend(if affordable {
                power(cost.as_bytes())?
            } else {
                game_string::localized_with(m, c"PEACEOFFER_WARGOAL_COST_CANTAFFORD".as_ptr() as usize, &[(c"COST", cost.as_bytes())])?
            });
            desc.extend(b" \n");
        }
        let humans = self.ctx.world.humans().read(m, 32768)?;
        r.better = BETTER.target().call(m, [at])? as u8 != 0 && (humans.is_empty() || humans.get(giver.index() as usize).is_some_and(|&v| v != 0));
        if r.better {
            desc.extend(b"\n(");
            desc.extend(game_string::unformatted(m, "PEACEBETTER_US")?);
            desc.extend(b")\n");
        }
        if NO_TRUCE.target().call(m, [at])? as u8 == 0 {
            let relation =
                crate::country(m, self.ctx, taker)?.relations().get(m, giver.index() as usize, 32768)?.ok_or("missing treaty relation".to_owned())?;
            let mut date = 0i32;
            TRUCE.target().call(m, [out(&mut date), relation.addr() + 0x34, r.cost as usize])?;
            let date = game_string::written(m, |s| hover::FORMAT_DATE.call(m, [input(&date), s, 0]))?.1;
            desc.extend(b"\n\n");
            desc.extend(game_string::localized_with(m, c"PEACEOFFER_TRUCE".as_ptr() as usize, &[(c"DATE", &date)])?);
            desc.push(b'\n');
        }
        self.estates(&mut desc, land)?;
        let overex = text(game_string::written(m, |s| PERCENT.target().call(m, [s, input(&(r.overextension / 100)), 1, 0]))?.1)?;
        let adm = yellow(r.adm)?;
        r.tips.extend([
            (c"dip_value", Tip::from(text(power(dip.as_bytes())?)?)),
            (
                c"adm_value",
                Tip::from(text(game_string::localized_with(
                    m,
                    c"PEACE_PROVINCE_CORING_COST".as_ptr() as usize,
                    &[(c"COUNTRY", who.as_bytes()), (c"ADM", adm.as_bytes())],
                )?)?),
            ),
            (
                c"overex_value",
                Tip::from(text(game_string::localized_with(
                    m,
                    c"PEACE_EFFECT_OVEREX".as_ptr() as usize,
                    &[(c"WHO", who.as_bytes()), (c"VALUE", overex.as_bytes())],
                )?)?),
            ),
            (c"opponent_shield", Tip::from(country_name(m, self.ctx, target)?)),
            (c"player_shield", Tip::from(who)),
        ]);
        r.labels.extend([
            (c"desc", text(desc)?),
            (c"prestige_value", text(signed(m, r.prestige, 1)?)?),
            (c"dip_value", dip),
            (c"adm_value", adm),
            (c"overex_value", overex),
            (c"aggressiveexp_value", text(game_string::written(m, |s| UNSIGNED.target().call(m, [s, input(&r.expansion), 1, 0]))?.1)?),
        ]);
        // `CPeaceView::GetTooltip` formats `inccash`, `deccash` and `cash`
        // without returning, falling through into a `peace_list` lookup on the
        // view's `+0x38` window pointer. Supply an empty stack stub for the
        // duration of these formatter calls so it returns the formatted text.
        let mut list_methods = [0usize; eu4_harmony_core_native::objects::GuiListBox::ENTRIES / 8 + 1];
        list_methods[eu4_harmony_core_native::objects::GuiListBox::ENTRIES / 8] = super::super::formatting::empty_entries as *const () as usize;
        let empty_list = super::super::formatting::EmptyList { methods: list_methods.as_ptr(), head: 0 };
        let mut window_methods = [0usize; eu4_harmony_core_native::objects::GuiWindow::FIND_LIST_BOX / 8 + 1];
        window_methods[eu4_harmony_core_native::objects::GuiWindow::FIND_LIST_BOX / 8] = super::super::formatting::empty_list as *const () as usize;
        let empty_window = super::super::formatting::EmptyWindow { methods: window_methods.as_ptr(), list: std::ptr::from_ref(&empty_list) as usize };
        m.write(self.base + 0x38, &(std::ptr::from_ref(&empty_window) as usize).to_le_bytes())?;
        let hover_result = (|| -> GResult<()> {
            for key in [
                c"inccash",
                c"deccash",
                c"cash",
                c"war_cb_icon",
                c"war_wargoal_icon",
                c"prestige_value",
                c"coalition_icon",
                c"aggressiveexp_value",
                c"secede_provinces",
                c"give_up_cores",
                c"return_cores",
                c"cancel_vassals",
                c"annul_treaties",
                c"release_nations",
                c"treaties",
                c"sort_receiver",
                c"sort_giver",
                c"sort_text",
                c"sort_cost",
                c"sort_prestige",
                c"sort_overex",
                c"sort_dip_cost",
                c"player_shield_AL",
                c"opponent_shield_AL",
                c"war_name",
                c"warscore",
            ] {
                if key == c"coalition_icon" && !r.coalition {
                    continue;
                }
                r.tips.push((key, native(m, layout::PEACE_HOVER, self.base, key)?));
            }
            Ok(())
        })();
        let _ = m.write(self.base + 0x38, &0usize.to_le_bytes());
        hover_result?;
        r.send_label = text(game_string::unformatted(m, if self.draft.demand { "SEND_DEMAND" } else { "SEND_OFFER" })?)?;
        let suggestion = Tip {
            main: text(game_string::unformatted(m, "SUGGEST_PEACE_DESC")?)?,
            delayed: if r.suggest {
                GameText::empty()
            } else {
                text(game_string::unformatted(m, if self.draft.demand { "SUGGEST_PEACE_IMPOSSIBLE" } else { "SURRENDER_IMPOSSIBLE" })?)?
            },
        };
        r.tips.push((if self.draft.demand { c"suggest_peace_button" } else { c"surrender_button" }, suggestion));
        Ok(())
    }
}
