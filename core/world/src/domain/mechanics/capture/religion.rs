//! The two religion strip windows share country state with the religion tab,
//! but use different slot rules, tooltips, and controls.
use super::*;
use crate::domain::{development, internal::denominations as d};
pub use eu4_harmony_core_domain::mechanics::capture::religion::Site;
use eu4_harmony_core_native::objects::{ChurchAspect, Religion, RouteOptions};
use eu4_harmony_remote::choices::PowerKind;

static HELD: CheckedCall<1> = CheckedCall::direct(0xe1766e, "e8 6d 76 c6 ff", "Number of controlled and converted holy sites");
static EFFECT: CheckedCall<4> = CheckedCall::direct(0xe17bb1, "e8 ba ed 9d ff", "Blessing effects for the viewer");
static TEXTURE: CheckedCall<2> = CheckedCall::direct(0x7f6df9, "e8 82 fe ff ff", "Blessing image path");
static CAN_BUY: CheckedCall<2> = CheckedCall::direct(0x139d464, "e8 e7 22 4b ff", "Religious reform group requirements");
static REFORM: CheckedCall<2> = CheckedCall::direct(0x139f024, "e8 e7 ed 02 ff", "Reform religion verdict and explanation");
static DOOM_CHANGE: CheckedCall<3> = CheckedCall::direct(0x139f6c0, "e8 eb ea 03 ff", "Yearly doom change and factors");
static AUTHORITY_CHANGE: CheckedCall<3> = CheckedCall::direct(0x139f30e, "e8 6d 01 04 ff", "Yearly religious authority change and factors");
static MONARCH_TITLE: CheckedCall<3> = CheckedCall::direct(0x139f3c0, "e8 0b 67 f7 fe", "Ruler title for religious authority");
const DOOM_MODIFIER: usize = 0x46d0;
const AUTHORITY_MODIFIER: usize = 0x4790;
const DESCRIPTION: usize = 0x88;
const GROUP_ACTIVE: usize = 0x18;
const GROUP_AVAILABLE: usize = 0x10;
const VALID: usize = 0x40;
const POTENTIAL_MET: usize = 0x30;

pub(super) fn points() -> Vec<Point> {
    vec![
        HELD.point(),
        EFFECT.point(),
        TEXTURE.point(),
        CAN_BUY.point(),
        REFORM.point(),
        DOOM_CHANGE.point(),
        AUTHORITY_CHANGE.point(),
        MONARCH_TITLE.point(),
        Point::keep(0x139fa25, "48 8d 88 d0 46 00 00", "Doom modifier").uses(&[DOOM_MODIFIER]),
        Point::keep(0x139f4b8, "48 8d 88 90 47 00 00", "Religious authority modifier").uses(&[AUTHORITY_MODIFIER]),
        Point::keep(0x139d281, "ff 90 88 00 00 00", "Religious reform description").uses(&[DESCRIPTION]),
        Point::keep(0x139ed91, "ff 50 18", "Active religious reform group").uses(&[GROUP_ACTIVE]),
        Point::keep(0x139eda9, "ff 50 10", "Religious reform group available to country").uses(&[GROUP_AVAILABLE]),
        Point::keep(0xe19dcd, "ff 50 40", "Blessing definition is valid").uses(&[VALID]),
        Point::keep(0xe19e02, "48 8b 9f 88 02 00 00 48 63 87 94 02 00 00", "Blessing selection conditions")
            .uses(&[ChurchAspect::POTENTIAL + containers::ARRAY_DATA, ChurchAspect::POTENTIAL + containers::ARRAY_COUNT]),
        Point::keep(0xe19e2b, "ff 50 30", "Evaluate blessing potential").uses(&[POTENTIAL_MET]),
    ]
}

pub(super) fn read(m: &Memory, ctx: &World, c: Country, p: &mut Page) -> GResult<()> {
    let Some(faith) = c.state_religion(m)? else { return Ok(()) };
    if p.window == Window::Blessings {
        blessings(m, ctx, c, faith, p)
    } else {
        reforms(m, c, faith, p)
    }
}

fn site_condition(m: &Memory, met: bool, key: &CStr, name: &GameText, faith: &[u8]) -> GResult<Tip> {
    let line = format_text(m, key, &[(c"NAME", name.as_bytes()), (c"RELIGION", faith)])?;
    let color = if met { b"\xa7G" } else { b"\xa7R" };
    Ok(text([color.as_slice(), line.as_bytes(), b"\xa7!"].concat())?.into())
}

fn holy_sites(m: &Memory, ctx: &World, faith: Religion, ids: &[i32], p: &mut Page) -> GResult<()> {
    let provinces = crate::province_array(m, ctx.world)?;
    let religion = faith.name().read(m)?;
    let faith_icon = faith.icon(m)?;
    let controlled_by = localized(m, "CONTROLLED_BY")?;
    for &id in ids {
        let Some(province) = provinces.get(id as usize) else { continue };
        let Some(shape) = province.geometry(m)? else { continue };
        let name = text(game_string::read(m, shape.addr() + ProvinceGeometry::NAME)?)?;
        let owner = province.owner(m)?;
        let local = province.religion(m)?;
        let mut row = Row::new(Group::HolySites, id as u64, name);
        row.country = owner.normal().then_some(owner);
        let controlled = match row.country {
            Some(tag) => country(m, ctx, tag)?.state_religion(m)? == Some(faith),
            None => false,
        };
        let converted = local == Some(faith);
        row.site = Site { faith_icon, controlled, converted, discovered: crate::domain::discovered(m, province, p.actor)? };
        row.sprite = text(format!("GFX_holy_site_{id}"))?;
        row.value = text([controlled_by.as_bytes(), nation(m, owner)?.as_bytes()].concat())?;
        if let Some(local) = local {
            row.detail = text(local.name().read(m)?)?;
        }
        let description = localized(m, &format!("HOLY_SITE_{id}_DESC"))?;
        row.tips.push((Field::SiteDescription, Tip::new(row.name.clone(), description)));
        row.tips.push((Field::SiteControl, site_condition(m, controlled, c"MUST_BE_CONTROLLED_BY_RELIGION", &row.name, &religion)?));
        row.tips.push((Field::SiteReligion, site_condition(m, converted, c"MUST_BE_RELIGION", &row.name, &religion)?));
        if !row.site.discovered {
            row.choice.tooltip = format_text(m, c"X_NOT_DISCOVERED_YET", &[(c"X", row.name.as_bytes())])?;
        }
        p.rows.push(row);
    }
    Ok(())
}

fn aspect(m: &Memory, actor: Tag, item: ChurchAspect, row: &mut Row) -> GResult<()> {
    row.name = text(game_string::localized(m, game_string::text_address(m, item.name().addr())?)?)?;
    row.detail = text(game_string::written(m, |out| EFFECT.target().call(m, [item.addr(), out, actor.0 as usize, RouteOptions::NO_TAG as usize]))?.1)?;
    row.sprite = text(game_string::written(m, |out| TEXTURE.target().call(m, [item.addr(), out]))?.1)?;
    Ok(())
}

fn select_prompt(sprite: &[u8]) -> &'static str {
    // The native hover branch compares the literal sprite name, even
    // when the faith key used to generate that sprite is "coptic".
    if sprite == b"GFX_copts_blessing_select_glow" {
        "CAN_PICK_BLESSING"
    } else {
        "CAN_VIEW_BLESSING"
    }
}

fn blessings(m: &Memory, ctx: &World, c: Country, faith: Religion, p: &mut Page) -> GResult<()> {
    let key = faith.key().key(m)?;
    let ids = faith.holy_sites().read(m, containers::MOST)?;
    let choices = d::religion_aspects(m, c, d::RELIGION_BLESSINGS)?;
    let slots = ids.len().min(choices.len());
    let held = HELD.target().call(m, [faith.addr()])? as u32 as usize;
    p.title = format_text(m, c"RELIGIOUS_FAITH", &[(c"RELIGIOUS", &faith.name().read(m)?)])?;
    p.value = text(format!("{held}/{slots}"))?;
    p.secondary = localized(m, &format!("{key}_blessings"))?;
    p.description = localized(m, &format!("pick_{key}_blessing"))?;
    holy_sites(m, ctx, faith, &ids, p)?;

    // The first unfilled slot always opens the list, even without a free blessing.
    let chosen = c.blessings().read(m, containers::MOST)?;
    let can_pick = strip::HOLY_SITES.call(m, [faith.addr()])? as u8 != 0 && chosen.len() < held;
    for slot in 0..slots {
        let mut row = Row::new(Group::Blessings, slot as u64, GameText::empty());
        if let Some(&item) = chosen.get(slot) {
            aspect(m, p.actor, item, &mut row)?;
            row.selected = true;
            row.choice.tooltip = row.name.clone();
            row.choice.delayed = row.detail.clone();
            if slot >= held {
                let lost = format_text(
                    m,
                    c"LOST_HOLY_SITES",
                    &[
                        (c"CURR", held.to_string().as_bytes()),
                        (c"MAX", slots.to_string().as_bytes()),
                        (c"NUM_LOST", (chosen.len() - held).to_string().as_bytes()),
                    ],
                )?;
                row.choice.delayed = text([row.detail.as_bytes(), b"\n\n", lost.as_bytes()].concat())?;
            }
        } else if slot == chosen.len() {
            row.branch = text(format!("GFX_{key}_blessing_select"))?;
            if can_pick {
                row.sprite = text(format!("GFX_{key}_blessing_select_glow"))?;
            }
            row.choice.tooltip = localized(m, select_prompt(row.sprite.as_bytes()))?;
        } else {
            row.choice.tooltip = localized(m, "BLESSINGS_EXPLAIN")?;
        }
        row.progress = u8::from(slot < held);
        p.rows.push(row);
    }
    let mut scope = Scope::new(m, p.actor, 0)?;
    'candidate: for (id, item) in choices.into_iter().enumerate() {
        if chosen.contains(&item) || m.call(m.vslot(item.addr(), VALID)?, &[item.addr()])? as u8 == 0 {
            continue;
        }
        for trigger in containers::array(m, item.potential_addr(), containers::MOST)? {
            if m.call(m.vslot(trigger, POTENTIAL_MET)?, &[trigger, scope.address()])? as u8 == 0 {
                continue 'candidate;
            }
        }
        let mut row = Row::new(Group::AvailableBlessings, id as u64, GameText::empty());
        aspect(m, p.actor, item, &mut row)?;
        let key = item.key().key(m)?;
        let (allowed, why) = game_string::written(m, |out| d::MAY_BLESS.call(m, [c.addr(), item.addr(), out]))?;
        let help = if allowed as u8 != 0 { format_text(m, c"PICK_BLESSING_DESC", &[(c"NAME", row.name.as_bytes())])? } else { text(why)? };
        row.choice = p.choice(&key, allowed as u8 != 0, Tip::new(help, localized(m, "BLESSINGS_EXPLAIN")?), d::blessing_text(p.actor, &key))?;
        if row.choice.command.is_some() {
            let desc = format_text(m, c"CONFIRM_PICK_BLESSING_DESC", &[(c"NAME", row.name.as_bytes())])?;
            let body = text([desc.as_bytes(), b"\n", row.detail.as_bytes()].concat())?;
            row.choice.prompt = Some(crate::domain::ConfirmPrompt::new(localized(m, "CONFIRM_PICK_BLESSING_TITLE")?, body));
        }
        p.rows.push(row);
    }
    Ok(())
}

fn append_paragraph(out: &mut Vec<u8>, line: &[u8]) {
    if !out.is_empty() && !out.ends_with(b"\n\n") {
        if !out.ends_with(b"\n") {
            out.push(b'\n')
        }
        out.push(b'\n')
    }
    out.extend_from_slice(line);
}

fn resource_tip(m: &Memory, c: Country, field: Field, value: i32) -> GResult<Tip> {
    let doom = field == Field::Doom;
    let (name, instant, change, effects, modifier) = if doom {
        ("doom", c"DOOM_TOOLTIP_INSTANT", &DOOM_CHANGE, "DOOM_TOOLTIP_EFFECTS", DOOM_MODIFIER)
    } else {
        ("authority", c"AUTHORITY_TOOLTIP_INSTANT", &AUTHORITY_CHANGE, "AUTHORITY_TOOLTIP_EFFECTS", AUTHORITY_MODIFIER)
    };
    let mut delta = 0i32;
    let (_, lines) = game_string::written(m, |out| change.target().call(m, [c.addr(), &raw mut delta as usize, out]))?;
    let (_, balance) = game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const delta as usize, 1, usize::from(!doom), 0]))?;
    let header = localized(m, name)?;
    let yearly = format_text(m, instant, &[(c"CHANGE", &balance)])?;
    let mut main = [b"\xa7Y".as_slice(), header.as_bytes(), b"\xa7!\n", yearly.as_bytes(), &lines].concat();
    let mut delayed = if doom {
        append_paragraph(&mut main, localized(m, "DOOM_TOOLTIP_MAX")?.as_bytes());
        localized(m, "DOOM_TOOLTIP_DESC")?
    } else {
        let title = if let Some(ruler) = c.ruler(m)? {
            game_string::written(m, |out| MONARCH_TITLE.target().call(m, [c.addr(), out, ruler.addr()]))?.1
        } else {
            vec![]
        };
        format_text(m, c"AUTHORITY_TOOLTIP_DESC", &[(c"MONARCHTITLE", &title)])?
    };
    if value >= 1000 {
        let at = crate::modifiers::of_country(m, c.addr())? + modifier;
        let lines = development::modifier_lines(m, at, false)?;
        delayed = text([delayed.as_bytes(), b"\n\n", localized(m, effects)?.as_bytes(), lines.as_bytes()].concat())?;
    }
    Ok(Tip::new(text(main)?, delayed))
}

fn can_afford_reform(m: &Memory, country: Country, actor: Tag, skill: PowerKind, index: i32) -> GResult<bool> {
    let price = power::cost(m, actor, d::BUY_RELIGIOUS_REFORM, skill, index)?;
    Ok(price <= power::points_of(m, country.addr(), skill)?)
}

fn reforms(m: &Memory, c: Country, faith: Religion, p: &mut Page) -> GResult<()> {
    if m.u8(c.addr() + strip::REFORMED)? == 0 {
        let (allowed, help) = game_string::written(m, |out| REFORM.target().call(m, [c.addr(), out]))?;
        p.actions.push((Action::ReformReligion, p.choice("reform_religion", allowed as u8 != 0, text(help)?, d::reform_religion_text(p.actor))?));
    }
    if strip::DOOM.call(m, [c.addr()])? as u8 != 0 {
        let value = m.i32(c.addr() + strip::DOOM_VALUE)?;
        p.value = number(value / 1000)?;
        p.tips.push((Field::Doom, resource_tip(m, c, Field::Doom, value)?));
    }
    if strip::shows_authority(m, c, faith.addr())? {
        let value = m.i32(c.addr() + strip::AUTHORITY_VALUE)?;
        p.secondary = number(value / 1000)?;
        p.tips.push((Field::Authority, resource_tip(m, c, Field::Authority, value)?));
    }
    for entry in c.religious_reforms().read(m, containers::MOST)? {
        let group = entry.group(m)?;
        if group == 0
            || m.call(m.vslot(group, GROUP_ACTIVE)?, &[group])? as u8 == 0
            || m.call(m.vslot(group, GROUP_AVAILABLE)?, &[group, p.actor.0 as usize])? as u8 == 0
        {
            continue;
        }
        let flags = entry.passed().read(m, containers::MOST)?;
        let power = d::reform_power(m, group)?;
        let can_buy = CAN_BUY.target().call(m, [group, p.actor.0 as usize])? as u8 != 0;
        let requirements = if can_buy {
            GameText::empty()
        } else {
            let (_from, mut scope) = Scope::with_country_from(m, p.actor, p.actor)?;
            let lines = scope.formatted_lines(group + d::REFORM_GROUP_CAN_BUY)?;
            text([localized(m, "IDEA_GROUP_CANNOT_TAKE")?.as_bytes(), &lines].concat())?
        };
        for (slot, item) in containers::pointers(m, group + d::REFORM_GROUP_REFORMS, containers::MOST)?.into_iter().enumerate() {
            if item == 0 {
                continue;
            }
            let index = m.i32(item + d::REFORM_INDEX)?;
            let key = game_string::key(m, item + d::REFORM_KEY)?;
            let mut row = Row::new(Group::ReligiousReforms, index as u64, development::modifier_name(m, item)?);
            row.selected = flags.get(slot).copied().unwrap_or(0) != 0;
            row.sprite = development::texture(m, item, 0)?;
            let desc = m.vslot(item, DESCRIPTION)?;
            let (_, description) = game_string::written(m, |out| m.call(desc, &[item, out, p.actor.0 as usize]))?;
            let effects = development::modifier_lines(m, item, false)?;
            let main = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7W\n", &description, b"\n", effects.as_bytes()].concat())?;
            let help = Tip::new(main, if row.selected { GameText::empty() } else { requirements.clone() });
            // The group controls visibility. The click also checks the price
            // before opening the dialog, including costs set by mods.
            row.applicable = !row.selected && can_buy;
            let affordable = row.applicable && can_afford_reform(m, c, p.actor, power, index)?;
            row.choice = p.choice(&key, affordable, help, d::reform_text(p.actor, index, power))?;
            if row.choice.command.is_some() {
                row.choice.prompt = Some(development::religious_idea_prompt(m, c, &row.name)?);
            }
            p.rows.push(row);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coptic_select_button_uses_the_view_prompt_even_with_a_free_blessing() {
        assert_eq!(select_prompt(b""), "CAN_VIEW_BLESSING");
        assert_eq!(select_prompt(b"GFX_coptic_blessing_select_glow"), "CAN_VIEW_BLESSING");
        assert_eq!(select_prompt(b"GFX_copts_blessing_select_glow"), "CAN_PICK_BLESSING");
    }

    #[test]
    fn a_reused_blessing_row_cannot_redirect_the_pending_order() {
        let actor = Tag(0x0100_0001_0048_5445);
        let mut page = Page::new(Window::Blessings, actor);
        let option = |key: &str| {
            let mut row = Row::new(Group::AvailableBlessings, 0, GameText::empty());
            row.choice = page.choice(key, true, GameText::empty(), d::blessing_text(actor, key)).unwrap();
            row
        };
        let original = option("first");
        let replacement = option("second");
        let held = original.choice.command.clone().unwrap();
        assert!(original.choice.prompt.is_none());
        assert_eq!(held.written.as_bytes(), br#"change_blessing={ aspect="first" country="ETH" }"#);
        page.rows.push(original);
        assert!(held.current(&page));
        page.rows[0] = replacement;
        assert!(!held.current(&page));
    }

    #[test]
    fn reform_confirmation_requires_the_groups_kind_of_power() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn price(_: usize, _: usize, _: usize, _: usize) -> i32 {
            40
        }
        let image = Image::new();
        image.u64(power::NO_ID, 0).function(power::COST.rva(), price as *const ());
        let actor = Tag(0x0100_0001_0054_5a41);
        let object = Object::new(Country::POWER_MIL + 4).i32(Country::POWER, 100).i32(Country::POWER_DIP, 39);
        let country = Country::from_addr(object.at()).unwrap();
        let m = image.memory();
        assert!(!can_afford_reform(m, country, actor, PowerKind::Dip, 7).unwrap());
        object.set(Country::POWER_DIP, &40i32.to_le_bytes());
        assert!(can_afford_reform(m, country, actor, PowerKind::Dip, 7).unwrap());
    }

    #[test]
    fn doom_warning_starts_after_one_blank_line() {
        for tail in [b"".as_slice(), b"\n", b"\n\n"] {
            let mut text = [b"\xa7R+4.0\xa7!".as_slice(), tail].concat();
            append_paragraph(&mut text, b"100");
            assert_eq!(text, b"\xa7R+4.0\xa7!\n\n100")
        }
    }
}
