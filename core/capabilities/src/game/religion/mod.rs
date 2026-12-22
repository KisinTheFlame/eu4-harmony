//! The religion view: following a personal deity or a cult, a church's
//! aspects and the rest of the view's buttons, inviting an Islamic school's
//! scholar, and the province view's holy orders, through the game's own
//! commands, with the view's own checks (docs/game/provinces/religion.md).
mod curia;
mod faith;
mod piety;

use super::commands::{write, Block};
use super::{action, conditions, content, Country, GResult, Session};
use eu4_harmony_core_native::objects::{ChurchAspect, Province, ProvinceState};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::choices::Choice;
#[cfg(test)]
use eu4_harmony_remote::choices::PowerKind;
use eu4_harmony_remote::ProvinceId;
use eu4_harmony_remote::religion::{args, ReligionOption};
use eu4_harmony_core_world::domain::internal::denominations::*;
pub use eu4_harmony_core_world::domain::internal::denominations::checks;
pub fn points() -> Vec<Point> {
    let mut points=eu4_harmony_core_world::domain::internal::denominations_points();
    points.extend(curia::points());
    points.extend(faith::points());
    points.extend(piety::points());
    points
}


fn option(m: &Memory, action: &str, key: String, current: bool, choice: Choice) -> GResult<ReligionOption> {
    Ok(ReligionOption { action: action.into(), name: content::name(m, &key)?, key, current, province: None, choice })
}

/// The deities and cults the religion view offers the player.
pub fn options(Session { m, ctx, .. }: Session) -> GResult<Vec<ReligionOption>> {
    let mut out = Vec::new();
    if has(m, HAS_DEITIES, ctx.country)? {
        let current = ctx.country.personal_deity(m)?;
        for deity in deities(m)? {
            if deity != current && !conditions::holds(m, deity + DEITY_POTENTIAL, ctx.player, 0)? {
                continue;
            }
            let key = game_string::key(m, deity + DEITY_KEY)?;
            out.push(option(m, "choose_deity", key, deity == current, deity_choice(m, ctx.country, ctx.player, deity)?)?);
        }
    }
    if has(m, HAS_CULTS, ctx.country)? {
        let current = ctx.country.cult(m)?;
        for cult in cults(m)? {
            let key = game_string::key(m, cult + CULT_KEY)?;
            out.push(option(m, "choose_cult", key, cult == current, cult_choice(m, ctx.country, ctx.player, cult)?)?);
        }
    }
    if let Some(church) = church(m, ctx.country)? {
        let chosen = slots(m, church)?;
        for aspect in religion_aspects(m, ctx.country, RELIGION_ASPECTS)? {
            let key = aspect.key().key(m)?;
            out.push(if chosen.contains(&aspect) {
                option(m, "remove_aspect", key, true, remove_choice(m, church)?)?
            } else {
                option(m, "add_aspect", key, false, add_choice(m, church, aspect)?)?
            });
        }
    }
    let taken = ctx.country.blessings().read(m, containers::MOST)?;
    for blessing in religion_aspects(m, ctx.country, RELIGION_BLESSINGS)? {
        let key = blessing.key().key(m)?;
        out.push(option(m, "choose_blessing", key, taken.contains(&blessing), blessing_choice(m, ctx.country, blessing)?)?);
    }
    if let Some(fervor) = fervor(m, ctx.country)? {
        let active = containers::pointers(m, fervor + FERVOR_ACTIVE, containers::MOST)?;
        for effect in fervor_effects(m)? {
            let on = active.contains(&effect);
            if !on && !conditions::holds(m, effect + FERVOR_POTENTIAL, ctx.player, 0)? {
                continue;
            }
            let key = game_string::key(m, effect + FERVOR_KEY)?;
            let (action, choice) = if on { ("disable_fervor", Choice::can(Vec::new())) } else { ("enable_fervor", enable_choice(m, fervor, effect)?) };
            out.push(option(m, action, key, on, choice)?);
        }
    }
    if has(m, HAS_ICONS, ctx.country)? {
        let current = ctx.country.icon(m)?;
        for icon in religion_list(m, ctx.country, RELIGION_ICONS)? {
            let key = game_string::key(m, icon + ICON_KEY)?;
            out.push(option(m, "commission_icon", key, icon == current, icon_choice(m, ctx.country, icon)?)?);
        }
        let name = content::name(m, "CONSECRATE_BUTTON")?;
        for (id, state) in states(m, &ctx)? {
            let choice = consecrate_choice(m, state)?;
            out.push(ReligionOption { action: "consecrate_metropolitan".into(), key: "consecrate_metropolitan".into(), name: name.clone(), current: false, province: Some(ProvinceId(id)), choice });
        }
    }
    if has(m, HAS_HARMONY, ctx.country)? {
        if let Some(now) = harmonizing(m, ctx.country)? {
            out.push(option(m, "stop_harmonizing", religion_key(m, now)?, true, Choice::can(Vec::new()))?);
        }
        for religion in harmony_candidates(m, ctx.country)? {
            out.push(option(m, "harmonize", religion_key(m, religion)?, false, Choice::can(Vec::new()))?);
        }
    }
    let reforms = reforms(m, ctx.country)?;
    if !reforms.is_empty() {
        for reform in &reforms {
            let choice = if reform.passed { Choice::can(Vec::new()) } else { reform_choice(m, ctx.country, ctx.player, reform)? };
            out.push(ReligionOption { action: "pass_reform".into(), name: content::name(m, &reform.key)?, key: reform.key.clone(), current: reform.passed, province: None, choice });
        }
        let choice = reform_religion_choice(m, ctx.country, &reforms)?;
        out.push(ReligionOption { action: "reform_religion".into(), key: "reform_religion".into(), name: content::name(m, "REFORM_RELIGION")?, current: false, province: None, choice });
    }
    out.extend(piety::options(m, &ctx)?);
    out.extend(curia::options(m, &ctx)?);
    let own = ctx.country.school(m)?;
    for school in schools(m, ctx.country)? {
        let key = game_string::key(m, school + SCHOOL_KEY)?;
        out.push(option(m, "invite_scholar", key, school == own, school_choice(m, ctx.player, ctx.country, school)?)?);
    }
    if religion(m, ctx.country)?.is_some() {
        for (key, order) in holy_orders(m)? {
            out.push(option(m, "establish_holy_order", key, false, order_choice(m, ctx.player, ctx.country, order)?)?);
        }
    }
    let taken = teachings_taken(m, ctx.country)?;
    for teaching in teachings(m, ctx.country)? {
        let key = teaching.key().key(m)?;
        let current = taken.contains(&teaching);
        let choice = if current { Choice::can(Vec::new()) } else { teaching_choice(m, ctx.country, teaching)? };
        out.push(option(m, "select_teaching", key, current, choice)?);
    }
    let secondary = ctx.country.secondary_religion(m)?;
    for religion in secondary_candidates(m, ctx.country)? {
        out.push(option(m, "choose_secondary_religion", religion_key(m, religion)?, secondary == Some(religion), Choice::can(Vec::new()))?);
    }
    Ok(out)
}

/// Takes a teaching of the player's religion's gurus.
pub fn select_teaching(Session { m, ctx, commands, .. }: Session, args::SelectTeaching { teaching: key }: args::SelectTeaching) -> GResult<()> {
    let teachings = teachings(m, ctx.country)?;
    if teachings.is_empty() {
        return Err(checks::not_of_religion("gurus' teachings"));
    }
    let mut found = None;
    for teaching in teachings {
        if teaching.key().key(m)? == key {
            found = Some(teaching);
            break;
        }
    }
    let Some(teaching) = found else {
        return Err(content::checks::not_found("teaching", &key));
    };
    if teachings_taken(m, ctx.country)?.contains(&teaching) {
        return Err(content::checks::not_now("the player has taken this teaching already"));
    }
    let text = write("select_teaching", Block::new().block("members", Block::new().tag("dummy", ctx.player.letters()).quoted("dummy", &key)));
    action::carry_out(commands, &teaching_choice(m, ctx.country, teaching)?, "take this teaching", || Ok(text))
}

/// Takes a religion as the player's secondary one.
pub fn choose_secondary_religion(Session { m, ctx, commands, .. }: Session, args::ChooseSecondaryReligion { religion: key }: args::ChooseSecondaryReligion) -> GResult<()> {
    for religion in secondary_candidates(m, ctx.country)? {
        if religion_key(m, religion)? == key {
            return action::carry_out(commands, &Choice::can(Vec::new()), "take this religion as the secondary one", || secondary_text(m, ctx.player, religion));
        }
    }
    Err(content::checks::not_found("secondary religion", &key))
}

/// Invites a scholar of a school of the player's religion's group.
pub fn invite_scholar(Session { m, ctx, commands, .. }: Session, args::InviteScholar { school: key }: args::InviteScholar) -> GResult<()> {
    let schools = schools(m, ctx.country)?;
    if schools.is_empty() {
        return Err(checks::not_of_religion("Islamic schools"));
    }
    let school = find(m, schools, SCHOOL_KEY, "school", &key)?;
    action::carry_out(commands, &school_choice(m, ctx.player, ctx.country, school)?, "invite this school's scholar", || scholar_text(m, ctx.player, school))
}

/// The state of the player's province `id`, or a refusal if the player does not own it or it is in no state.
fn own_state(m: &Memory, ctx: &super::Ctx, id: u32) -> GResult<ProvinceState> {
    let Some(province) = Province::from_addr(super::with_state(|s| s.geography.province_address(m, ctx, id))?) else {
        return Err(content::checks::not_now(format!("province {id} is not the player's")));
    };
    if province.owner(m)? != ctx.player {
        return Err(content::checks::not_now(format!("province {id} is not the player's")));
    }
    province.state(m)?.ok_or_else(|| content::checks::not_now(format!("province {id} is in no state")))
}

/// Establishes a holy order in a state of the player's.
pub fn establish_holy_order(Session { m, ctx, commands, .. }: Session, args::EstablishHolyOrder { order: key, province: ProvinceId(id) }: args::EstablishHolyOrder) -> GResult<()> {
    let Some(&(_, order)) = holy_orders(m)?.iter().find(|(k, _)| *k == key) else {
        return Err(content::checks::not_found("holy order", &key));
    };
    let state = own_state(m, &ctx, id)?;
    let order_choice = order_choice(m, ctx.player, ctx.country, order)?;
    let (may, lines) = content::checked(m, |t| Ok(MAY_ORDER_STATE.call(m, [state.addr(), ctx.player.0 as usize, t])?))?;
    let there = state.read_at::<usize>(m, STATE_ORDER)? != 0;
    let choice = if order_choice.can && may && !there {
        order_choice
    } else {
        let mut reasons = order_choice.reasons;
        reasons.extend(lines);
        if there {
            reasons.push(checks::ORDER_THERE.to_string());
        }
        Choice::cannot(reasons, order_choice.cost)
    };
    action::carry_out(commands, &choice, "establish this holy order there", || Ok(holy_order_text(ctx.player, id, &key)))
}

/// The player's states, each once: the number of its first province of the
/// player's and the state.
fn states(m: &Memory, ctx: &super::Ctx) -> GResult<Vec<(u32, ProvinceState)>> {
    let (ids, count) = (ctx.country.owned(m)?, ctx.country.owned_count(m)?);
    let mut out: Vec<(u32, ProvinceState)> = Vec::new();
    for i in 0..count.clamp(0, containers::MOST as i32) as usize {
        let id = m.u32(ids + i * 4)?;
        let Some(province) = Province::from_addr(super::with_state(|s| s.geography.province_address(m, ctx, id))?) else {
            continue;
        };
        if let Some(state) = province.state(m)? {
            if out.iter().all(|&(_, s)| s != state) {
                out.push((id, state));
            }
        }
    }
    Ok(out)
}

fn find_aspect(m: &Memory, list: Vec<ChurchAspect>, kind: &str, key: &str) -> GResult<ChurchAspect> {
    for item in list {
        if item.key().key(m)? == key {
            return Ok(item);
        }
    }
    Err(content::checks::not_found(kind, key))
}

fn find(m: &Memory, list: Vec<usize>, key_at: usize, kind: &str, key: &str) -> GResult<usize> {
    for item in list {
        if game_string::key(m, item + key_at)? == key {
            return Ok(item);
        }
    }
    Err(content::checks::not_found(kind, key))
}

/// Follows a personal deity.
pub fn choose_deity(Session { m, ctx, commands, .. }: Session, args::ChooseDeity { deity: key }: args::ChooseDeity) -> GResult<()> {
    if !has(m, HAS_DEITIES, ctx.country)? {
        return Err(checks::not_of_religion("personal deities"));
    }
    let deity = find(m, deities(m)?, DEITY_KEY, "personal deity", &key)?;
    if !conditions::holds(m, deity + DEITY_POTENTIAL, ctx.player, 0)? {
        return Err(content::checks::not_found("personal deity", &key));
    }
    action::carry_out(commands, &deity_choice(m, ctx.country, ctx.player, deity)?, "follow this deity", || Ok(deity_text(ctx.player, &key)))
}

/// Embraces a cult.
pub fn choose_cult(Session { m, ctx, commands, .. }: Session, args::ChooseCult { cult: key }: args::ChooseCult) -> GResult<()> {
    if !has(m, HAS_CULTS, ctx.country)? {
        return Err(checks::not_of_religion("cults"));
    }
    let cult = find(m, cults(m)?, CULT_KEY, "cult", &key)?;
    action::carry_out(commands, &cult_choice(m, ctx.country, ctx.player, cult)?, "embrace this cult", || Ok(cult_text(ctx.player, &key)))
}

/// The player's church, or the refusal for a religion without one.
fn own_church(m: &Memory, country: Country) -> GResult<usize> {
    church(m, country)?.ok_or_else(|| checks::not_of_religion("church aspects"))
}

/// Adds an aspect to the player's church.
pub fn add_aspect(Session { m, ctx, commands, .. }: Session, args::AddAspect { aspect: key }: args::AddAspect) -> GResult<()> {
    let church = own_church(m, ctx.country)?;
    let aspect = find_aspect(m, religion_aspects(m, ctx.country, RELIGION_ASPECTS)?, "church aspect", &key)?;
    if slots(m, church)?.contains(&aspect) {
        return Err(content::checks::not_now(format!("the church has {key} already")));
    }
    action::carry_out(commands, &add_choice(m, church, aspect)?, "add this aspect", || Ok(aspect_text(ctx.player, &key, ADD)))
}

/// Removes an aspect from the player's church.
pub fn remove_aspect(Session { m, ctx, commands, .. }: Session, args::RemoveAspect { aspect: key }: args::RemoveAspect) -> GResult<()> {
    let church = own_church(m, ctx.country)?;
    find_aspect(m, slots(m, church)?, "aspect of the church", &key)?;
    action::carry_out(commands, &remove_choice(m, church)?, "remove this aspect", || Ok(aspect_text(ctx.player, &key, REMOVE)))
}

/// Takes a blessing.
pub fn choose_blessing(Session { m, ctx, commands, .. }: Session, args::ChooseBlessing { blessing: key }: args::ChooseBlessing) -> GResult<()> {
    let blessings = religion_aspects(m, ctx.country, RELIGION_BLESSINGS)?;
    if blessings.is_empty() {
        return Err(checks::not_of_religion("blessings"));
    }
    let blessing = find_aspect(m, blessings, "blessing", &key)?;
    action::carry_out(commands, &blessing_choice(m, ctx.country, blessing)?, "take this blessing", || Ok(blessing_text(ctx.player, &key)))
}

/// Passes a religious reform.
pub fn pass_reform(Session { m, ctx, commands, .. }: Session, args::PassReform { reform: key }: args::PassReform) -> GResult<()> {
    let reforms = reforms(m, ctx.country)?;
    if reforms.is_empty() {
        return Err(checks::not_of_religion("religious reforms"));
    }
    let Some(reform) = reforms.iter().find(|r| r.key == key) else {
        return Err(content::checks::not_found("religious reform", &key));
    };
    if reform.passed {
        return Err(content::checks::not_now(format!("{key} is passed already")));
    }
    let power = reform_power(m, reform.group)?;
    action::carry_out(commands, &reform_choice(m, ctx.country, ctx.player, reform)?, "pass this reform", || Ok(reform_text(ctx.player, reform.index, power)))
}

/// Reforms the religion, once every reform is passed.
pub fn reform_religion(Session { m, ctx, commands, .. }: Session, _: args::ReformReligion) -> GResult<()> {
    let reforms = reforms(m, ctx.country)?;
    if reforms.is_empty() {
        return Err(checks::not_of_religion("religious reforms"));
    }
    action::carry_out(commands, &reform_religion_choice(m, ctx.country, &reforms)?, "reform the religion", || Ok(reform_religion_text(ctx.player)))
}

/// The player's fervor and the effect named `key` the view lists, or the
/// refusals.
fn fervor_effect(m: &Memory, ctx: &super::Ctx, key: &str) -> GResult<(usize, usize, bool)> {
    let fervor = fervor(m, ctx.country)?.ok_or_else(|| checks::not_of_religion("fervor"))?;
    let effect = find(m, fervor_effects(m)?, FERVOR_KEY, "fervor effect", key)?;
    let on = containers::pointers(m, fervor + FERVOR_ACTIVE, containers::MOST)?.contains(&effect);
    if !on && !conditions::holds(m, effect + FERVOR_POTENTIAL, ctx.player, 0)? {
        return Err(content::checks::not_found("fervor effect", key));
    }
    Ok((fervor, effect, on))
}

/// Turns a fervor effect on.
pub fn enable_fervor(Session { m, ctx, commands, .. }: Session, args::EnableFervor { effect: key }: args::EnableFervor) -> GResult<()> {
    let (fervor, effect, on) = fervor_effect(m, &ctx, &key)?;
    if on {
        return Err(content::checks::not_now(format!("{key} is on already")));
    }
    action::carry_out(commands, &enable_choice(m, fervor, effect)?, "turn this fervor effect on", || Ok(fervor_text(ctx.player, &key)))
}

/// Turns a fervor effect off.
pub fn disable_fervor(Session { m, ctx, commands, .. }: Session, args::DisableFervor { effect: key }: args::DisableFervor) -> GResult<()> {
    let (_, _, on) = fervor_effect(m, &ctx, &key)?;
    if !on {
        return Err(content::checks::not_now(format!("{key} is not on")));
    }
    action::carry_out(commands, &Choice::can(Vec::new()), "turn this fervor effect off", || Ok(fervor_text(ctx.player, &key)))
}

/// Commissions an icon.
pub fn commission_icon(Session { m, ctx, commands, .. }: Session, args::CommissionIcon { icon: key }: args::CommissionIcon) -> GResult<()> {
    if !has(m, HAS_ICONS, ctx.country)? {
        return Err(checks::not_of_religion("icons"));
    }
    let icons = religion_list(m, ctx.country, RELIGION_ICONS)?;
    for (place, &icon) in icons.iter().enumerate() {
        if game_string::key(m, icon + ICON_KEY)? == key {
            return action::carry_out(commands, &icon_choice(m, ctx.country, icon)?, "commission this icon", || Ok(icon_text(ctx.player, place)));
        }
    }
    Err(content::checks::not_found("icon", &key))
}

/// Consecrates a metropolitan in a state of the player's.
pub fn consecrate_metropolitan(Session { m, ctx, commands, .. }: Session, args::ConsecrateMetropolitan { province: ProvinceId(id) }: args::ConsecrateMetropolitan) -> GResult<()> {
    if !has(m, HAS_ICONS, ctx.country)? {
        return Err(checks::not_of_religion("metropolitans"));
    }
    let state = own_state(m, &ctx, id)?;
    action::carry_out(commands, &consecrate_choice(m, state)?, "consecrate a metropolitan there", || Ok(consecrate_text(ctx.player, id)))
}

/// Starts harmonizing with a religion, or its group when it is of another.
pub fn harmonize(Session { m, ctx, commands, .. }: Session, args::Harmonize { religion: key }: args::Harmonize) -> GResult<()> {
    if !has(m, HAS_HARMONY, ctx.country)? {
        return Err(checks::not_of_religion("harmony"));
    }
    for religion in harmony_candidates(m, ctx.country)? {
        if religion_key(m, religion)? == key {
            let number = religion.index(m)?;
            return action::carry_out(commands, &Choice::can(Vec::new()), "harmonize with this religion", || Ok(harmonize_text(ctx.player, number)));
        }
    }
    Err(content::checks::not_found("religion to harmonize with", &key))
}

/// Stops the harmonization going on.
pub fn stop_harmonizing(Session { m, ctx, commands, .. }: Session, _: args::StopHarmonizing) -> GResult<()> {
    if !has(m, HAS_HARMONY, ctx.country)? {
        return Err(checks::not_of_religion("harmony"));
    }
    if harmonizing(m, ctx.country)?.is_none() {
        return Err(content::checks::not_now("the player harmonizes with no religion now"));
    }
    action::carry_out(commands, &Choice::can(Vec::new()), "stop harmonizing", || Ok(harmonize_text(ctx.player, -1)))
}


crate::catalogue::bind! {
    eu4_harmony_remote::religion: ReligionRequest => ReligionAnswer;
    CommissionIcon => commission_icon;
    InviteScholar => invite_scholar;
    EstablishHolyOrder => establish_holy_order;
    ChooseSecondaryReligion => choose_secondary_religion;
    SelectTeaching => select_teaching;
    ConsecrateMetropolitan => consecrate_metropolitan;
    Harmonize => harmonize;
    StopHarmonizing => stop_harmonizing;
    EnableFervor => enable_fervor;
    DisableFervor => disable_fervor;
    Options => options;
    ChooseDeity => choose_deity;
    ChooseCult => choose_cult;
    AddAspect => add_aspect;
    RemoveAspect => remove_aspect;
    ChooseBlessing => choose_blessing;
    DefenderOfTheFaith => faith::defender;
    ClaimDefenderOfTheFaith => faith::claim;
    PassReform => pass_reform;
    ReformReligion => reform_religion;
    EnforceFaithfulAdherence => piety::enforce;
    CallOnReligiousFollowers => piety::call;
    TakePapalAction => curia::take_papal_action;
    CallEcumenicalCouncil => curia::call_ecumenical_council;
    BuyIndulgence => curia::buy_indulgence;
    InvestPapalInfluence => curia::invest_papal_influence;
    PickGoldenBull => curia::pick_golden_bull;
}

#[cfg(test)]
mod tests {
    use eu4_harmony_core_world::Tag;
    use super::*;
    use crate::game::{
        buffers::{self, Image, Object},
        commands::record,
        As, Caller, Fail, Status,
    };

    fn tag(letters: &[u8; 3]) -> Tag {
        let mut bytes = [0u8; 8];
        bytes[..3].copy_from_slice(letters);
        Tag(u64::from_le_bytes(bytes))
    }

    #[test]
    fn the_commands_name_the_deity_or_the_cult_and_the_country() {
        assert_eq!(deity_text(tag(b"VIJ"), "shiva"), r#"personal_deity={ personal_deity="shiva" country="VIJ" }"#);
        assert_eq!(cult_text(tag(b"KON"), "yemoja_cult"), r#"fetishist_cult={ country="KON" fetishist_cult="yemoja_cult" }"#);
        assert_eq!(aspect_text(tag(b"SWE"), "allow_usury_aspect", ADD), r#"change_church_aspect={ aspect="allow_usury_aspect" country="SWE" operation=0 }"#);
        assert_eq!(aspect_text(tag(b"SWE"), "allow_usury_aspect", REMOVE), r#"change_church_aspect={ aspect="allow_usury_aspect" country="SWE" operation=1 }"#);
        assert_eq!(blessing_text(tag(b"ETH"), "legitimize_government"), r#"change_blessing={ aspect="legitimize_government" country="ETH" }"#);
        assert_eq!(reform_text(tag(b"AZT"), 3, PowerKind::Adm), r#"spend_power_command={ country="AZT" power={ data=3 category=31 skill=0 } }"#);
        assert_eq!(reform_religion_text(tag(b"AZT")), r#"reform_religion_command={ country="AZT" }"#);
        assert_eq!(fervor_text(tag(b"SWI"), "fervor_war"), r#"toggle_fervor_effect={ country="SWI" effect=fervor_war }"#);
        assert_eq!(harmonize_text(tag(b"MNG"), 14), r#"harmonize_with_religion={ country="MNG" religion=14 }"#);
        assert_eq!(harmonize_text(tag(b"MNG"), -1), r#"harmonize_with_religion={ country="MNG" religion=-1 }"#);
        assert_eq!(icon_text(tag(b"RUS"), 2), r#"commission_icon={ country="RUS" icon=2 }"#);
        assert_eq!(consecrate_text(tag(b"RUS"), 295), r#"consecrate_patriarch_command={ country="RUS" province=295 }"#);
    }

    /// A country whose state religion is none: neither deities nor cults are
    /// The establish command writes the province, the order and the
    /// country, as its members' writer does.
    #[test]
    fn a_holy_order_is_written_as_its_members() {
        assert_eq!(holy_order_text(tag(b"CAS"), 217, "santiago_order"), r#"establish_holy_order={ members={ dummy=217 dummy="santiago_order" dummy="CAS" } }"#);
    }

    /// offered, and choosing one is refused before anything is posted.
    #[test]
    fn a_religion_without_them_offers_none() {
        let image = Image::new();
        let fra = tag(b"FRA");
        let country = Object::country(fra, Country::TEACHINGS + 0x20);
        let countries = Object::countries(&[&country]);
        let session = || buffers::session(image.memory(), 0, fra, country.at(), countries.at(), Caller::Remote(As::Player));
        assert!(options(session()).unwrap().is_empty());
        let Err(Fail { status, message }) = choose_deity(session(), args::ChooseDeity { deity: "shiva".into() }) else { panic!("a deity was followed") };
        assert_eq!((status, message.as_str()), (Status::Rejected, "the player's religion has no personal deities"));
        let Err(Fail { status, .. }) = choose_cult(session(), args::ChooseCult { cult: "yemoja_cult".into() }) else { panic!("a cult was embraced") };
        assert_eq!(status, Status::Rejected);
        assert!(record::posted().is_empty());
        drop((country, countries, image));
    }
}
