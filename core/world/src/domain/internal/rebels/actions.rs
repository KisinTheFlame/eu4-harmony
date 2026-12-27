//! Each template has its own applicability test. Disabled rows still supply
//! the native reason. The three province groups follow the same province list.
use super::*;
use crate::{
    domain::{governance::cultures, ConfirmPrompt, ProvinceId},
    economy::{
        localized as format_text,
        Value::{Fixed, Integer, Text},
    },
    power::Spending,
    Province,
};
use eu4_harmony_remote::choices::PowerKind;
#[cfg(test)]
mod tests;

const ALLOW_DEMANDS: usize = 0x306;
const STABILITY: usize = 0x307;
const BUILD_CORE: usize = 0x308;
const MISSIONARY: usize = 0x309;
const CHANGE_CULTURE: usize = 0x30a;
const WILL_NEGOTIATE: usize = 0x128;
const MAY_NEGOTIATE: usize = 0x1a0;
const RELIGION: usize = 0x50;
const REDUCE: usize = 0x233deec;
const EXTRA: usize = 0x233e4c8;
const DEMANDS_TOKEN: usize = 0x2cc8;
const HARSH_TOKEN: usize = 0x3586;
const CORE_FLAGS: usize = 0x10000;

static PERCENTAGE: CheckedCall<5> = CheckedCall::direct(0xf9a80b, "e8 80 16 52 00", "Extra rebel strength as a percentage");
static HAS_MISSIONARY: CheckedCall<1> = CheckedCall::direct(0xf9c1f1, "e8 2a e1 a7 ff", "Exclude ongoing conversions in rebel provinces");
static DURATION: CheckedCall<5> = CheckedCall::direct(0xf98e5b, "e8 70 c1 3b ff", "Conversion time in a rebel province");
static CAN_CONVERT: CheckedCall<3> = CheckedCall::direct(0xf98f5b, "e8 e0 2a 3f ff", "Culture conversion in a rebel province");
static MONTHS: CheckedCall<3> = CheckedCall::direct(0xf997b4, "e8 77 1d 3f ff", "Duration of culture conversion in a rebel province");
static CAN_CORE: CheckedCall<2> = CheckedCall::direct(0xf97e60, "e8 8b 9b 3e ff", "Eligibility to core a rebel province");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf96f11, "80 b9 06 03 00 00 00", "A faction that will negotiate").uses(&[ALLOW_DEMANDS]),
        Point::keep(0xf97012, "48 81 c1 28 01 00 00", "Conditions for rebel negotiations").uses(&[WILL_NEGOTIATE]),
        Point::keep(0xf97164, "48 81 c1 a0 01 00 00", "Conditions for accepting rebel demands").uses(&[MAY_NEGOTIATE]),
        Point::keep(0xf9734e, "41 b8 c8 2c 00 00", "Absolutism for accepting rebel demands").uses(&[DEMANDS_TOKEN]),
        Point::keep(0xf9b967, "80 be 07 03 00 00 00", "Show stability in the rebel dialog").uses(&[STABILITY]),
        Point::keep(0xf9bee7, "80 be 08 03 00 00 00", "Show coring in the rebel dialog").uses(&[BUILD_CORE]),
        Point::keep(0xf9c144, "80 be 09 03 00 00 00", "Show missionaries in the rebel dialog").uses(&[MISSIONARY]),
        Point::keep(0xf9c480, "80 be 0a 03 00 00 00", "Show culture conversion in the rebel dialog").uses(&[CHANGE_CULTURE]),
        Point::keep(0xf9bf37, "49 8b 8d 98 04 00 00 4d 8b 85 90 04 00 00", "Skip existing cores").uses(&[Province::CORES, Province::CORES + 8]),
        Point::keep(0xf9c16f, "48 8b 81 30 0f 00 00 49 39 47 50", "Compare state and rebel religions").uses(&[crate::Country::STATE_RELIGION, RELIGION]),
        Point::keep(0xf9c1e5, "49 39 85 48 04 00 00", "Skip provinces of the state religion").uses(&[Province::RELIGION]),
        Point::keep(0xf9c4ee, "49 8b 95 40 04 00 00 48 3b 91 28 12 00 00", "Compare rebel province culture to primary culture")
            .uses(&[Province::CULTURE, crate::Country::PRIMARY_CULTURE]),
        Point::keep(0xf9e2d1, "8b 05 15 fc 39 01", "Uprising progress removed by harsh treatment").uses(&[REDUCE]),
        Point::keep(0xf9e379, "41 b8 86 35 00 00", "Absolutism for harsh treatment").uses(&[HARSH_TOKEN]),
        Point::keep(0xf9a7e9, "8b 0d d9 3c 3a 01", "Extra strength of a provoked revolt").uses(&[EXTRA]),
        Point::keep(0xf97e50, "c7 44 24 40 00 00 01 00", "Core eligibility flags in the rebel dialog").uses(&[CORE_FLAGS]),
        PERCENTAGE.point(),
        HAS_MISSIONARY.point(),
        DURATION.point(),
        CAN_CONVERT.point(),
        MONTHS.point(),
        CAN_CORE.point(),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AcceptDemands,
    Stability,
    HarshTreatment,
    ProvokeRevolt,
    BuildCore,
    SendMissionary,
    ChangeCulture,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub kind: Kind,
    pub choice: Choice,
    pub label: GameText,
    pub confirmation: Option<ConfirmPrompt>,
    pub province: Option<ProvinceId>,
}

pub(in crate::domain::internal) fn action_bytes(rows: &[Action]) -> usize {
    std::mem::size_of_val(rows)
        + rows.iter().map(|r| r.label.byte_len() + r.choice.bytes() + r.confirmation.as_ref().map_or(0, ConfirmPrompt::bytes)).sum::<usize>()
}

impl Action {
    fn new(kind: Kind, tip: Tip) -> Self {
        Self { kind, choice: Choice { title: tip.main, detail: tip.delayed, command: None }, label: GameText::empty(), confirmation: None, province: None }
    }

    fn enable(&mut self, m: &Memory, f: RebelFaction, owner: Tag, confirmed_amount: i32) -> GResult<()> {
        self.choice.command =
            Some(Command::Rebel(Order { faction: f.id(m)?, seed: f.seed(m)?, kind: self.kind, province: self.province, owner, confirmed_amount }));
        Ok(())
    }
}

pub(super) fn faction_scope<'m>(m: &'m Memory, actor: Tag, f: RebelFaction) -> GResult<Box<Scope<'m>>> {
    let mut s = Scope::seeded(m, actor, 0, DecisionSeed(f.seed(m)? as i32))?;
    m.write(s.address() + scope::REBEL_FACTION, &f.id(m)?.to_ne_bytes())?;
    Ok(s)
}

pub(super) fn refusal(m: &Memory, actor: Tag, f: RebelFaction, kind: RebelFactionType) -> GResult<Option<GameText>> {
    // Ordered play is single-player. The multiplayer nation-ruining check
    // queries the map manager and must stay out of this evaluation.
    if m.u8(kind.addr() + ALLOW_DEMANDS)? == 0 {
        return Ok(Some(localized(m, "REBELS_NEVER_NEGOTIATE")?));
    }
    if f.persistent(m)? {
        return Ok(Some(localized(m, "CANT_NEGOTIATE_WHILE_SUPPORTED")?));
    }
    let mut scope = faction_scope(m, actor, f)?;
    for (offset, key) in [(WILL_NEGOTIATE, "WONT_NEGOTIATE"), (MAY_NEGOTIATE, "CANT_NEGOTIATE")] {
        let trigger = kind.addr() + offset;
        if !scope.holds(trigger)? {
            let lines = trim(m, &scope.formatted_lines(trigger)?)?;
            return Ok(Some(text([localized(m, key)?.as_bytes(), b"\n", lines.as_bytes()].concat())?));
        }
    }
    Ok(None)
}

pub(super) fn shows_stability(m: &Memory, kind: RebelFactionType) -> GResult<bool> {
    Ok(m.u8(kind.addr() + STABILITY)? != 0)
}

fn harsh(m: &Memory, ctx: &Ctx, f: RebelFaction) -> GResult<Action> {
    let (may, why) = game_string::written(m, |out| expansion::MAY_TREAT_HARSHLY.call(m, [ctx.country.addr(), f.addr(), out, 0]))?;
    let cost = Spending::new(m, expansion::HARSH_TREATMENT, PowerKind::Mil, 0)?.about_id(f.id(m)?).cost_breakdown(m, ctx.player)?;
    let reduce = m.i32(m.at(REDUCE))?;
    let main =
        if may as u8 != 0 { format_text(m, c"HARSHTREATMENT_SPEND_DESC", [(c"MIL", Integer(cost.points)), (c"REDUCE", Fixed(reduce))])? } else { text(why)? };
    let main = text([main.as_bytes(), b"\n", &cost.modifiers].concat())?;
    let mut row = Action::new(Kind::HarshTreatment, Tip::new(main, localized(m, "desc_harsh_treatment")?));
    if may as u8 != 0 {
        let name = f.display().read(m)?;
        let body = format_text(m, c"CONFIRMHARSHTREATMENTTEXT", [(c"MIL", Integer(cost.points)), (c"NAME", Text(&name)), (c"REDUCE", Fixed(reduce))])?;
        row.confirmation =
            Some(ConfirmPrompt { title: localized(m, "CONFIRMHARSHTREATMENT")?, body: stability::with_absolutism(m, ctx, HARSH_TOKEN, body.as_bytes())? });
        row.enable(m, f, ctx.player, cost.points)?;
    }
    Ok(row)
}

pub(super) fn provoked_size(m: &Memory, ctx: &Ctx, f: RebelFaction) -> GResult<i32> {
    let mut extra = m.i32(m.at(EXTRA))?;
    let mut list = ArmyArray::new(m);
    Ok(ARMY.target().call(
        m,
        [ctx.player.index() as usize, ctx.country.addr(), f.addr(), &raw mut list as usize, 0, RouteOptions::NO_TAG as usize, &raw mut extra as usize],
    )? as i32)
}

fn provoke(m: &Memory, ctx: &Ctx, f: RebelFaction) -> GResult<Action> {
    let (may, why) = game_string::written(m, |out| expansion::MAY_PROVOKE.call(m, [f.addr(), out]))?;
    let mut row = Action::new(Kind::ProvokeRevolt, Tip::new(text(why)?, localized(m, "PROVOKE_REVOLT_DELAYED")?));
    if may as u8 != 0 {
        let size = provoked_size(m, ctx, f)?;
        let extra = m.i32(m.at(EXTRA))?;
        let (_, percent) = game_string::written(m, |out| PERCENTAGE.target().call(m, [out, &raw const extra as usize, 0, 0, 1]))?;
        row.choice.title = format_text(m, c"PROVOKE_REVOLT_INSTANT", [(c"SIZE", Integer(size)), (c"EXTRA", Text(&percent))])?;
        let name = f.display().read(m)?;
        let body = format_text(m, c"PROVOKE_REVOLT_CONFIRM", [(c"NAME", Text(&name)), (c"BONUS", Text(&percent)), (c"SIZE", Integer(size))])?;
        row.confirmation = Some(ConfirmPrompt { title: localized(m, "PROVOKE_REVOLT")?, body });
        row.enable(m, f, ctx.player, size)?;
    }
    Ok(row)
}

pub(super) fn offered(m: &Memory, ctx: &Ctx, f: RebelFaction, kind: RebelFactionType, p: Province, action: Kind) -> GResult<bool> {
    let base = kind.addr();
    Ok(match action {
        Kind::BuildCore => m.u8(base + BUILD_CORE)? != 0 && !p.cores().read(m, containers::MOST)?.iter().any(|t| t.index() == ctx.player.index()),
        Kind::SendMissionary => {
            if m.u8(base + MISSIONARY)? == 0 {
                return Ok(false);
            }
            let state = ctx.country.state_religion(m)?;
            state.map_or(0, |r| r.addr()) != m.ptr(f.addr() + RELIGION)? && p.religion(m)? != state && HAS_MISSIONARY.target().call(m, [p.addr()])? as u8 == 0
        }
        Kind::ChangeCulture => {
            if m.u8(base + CHANGE_CULTURE)? == 0 {
                return Ok(false);
            }
            let Some(culture) = p.culture(m)? else { return Ok(false) };
            Some(culture) != ctx.country.primary_culture(m)? || !cultures::accepts(m, ctx.country, culture)?
        }
        _ => false,
    })
}

pub(super) fn can_core(m: &Memory, ctx: &Ctx, p: Province) -> GResult<bool> {
    let check = [p.addr(), 0, CORE_FLAGS];
    Ok(CAN_CORE.target().call(m, [ctx.country.addr(), check.as_ptr() as usize])? as u8 != 0
        && Spending::about_province(m, orders::CORE as usize, p.addr(), 0)?.cost(m, ctx.player)? <= ctx.country.power(m)?)
}

pub(super) fn can_convert(m: &Memory, ctx: &Ctx, p: Province) -> GResult<bool> {
    Ok(CAN_CONVERT.target().call(m, [ctx.country.addr(), p.addr(), 0])? as u8 != 0
        && Spending::about_province(m, orders::CULTURE as usize, p.addr(), 1)?.cost(m, ctx.player)? <= ctx.country.power_dip(m)?)
}

fn conversion_tip(m: &Memory, ctx: &Ctx, p: Province) -> GResult<Tip> {
    let c = ctx.country;
    let (_, why) = game_string::written(m, |out| CAN_CONVERT.target().call(m, [c.addr(), p.addr(), out]))?;
    if why.len() > 1 {
        return Ok(text(why)?.into());
    }
    let cost = Spending::about_province(m, orders::CULTURE as usize, p.addr(), 1)?.cost_breakdown(m, ctx.player)?;
    let points = cost.points.to_string();
    let available = c.power_dip(m)?;
    let main = if available < cost.points {
        format_text(m, c"NOCHA_NO_POINTS", [(c"COST", Text(points.as_bytes())), (c"VAL", Text(available.to_string().as_bytes()))])?
    } else if let Some(primary) = c.primary_culture(m)? {
        let culture = game_string::read(m, primary.addr() + cultures::culture::NAME)?;
        let price = format_text(m, c"CHANGE_CULTURE_EXPLAIN_BUY", [(c"POINTS", Text(points.as_bytes())), (c"CULTURE", Text(&culture))])?;
        let (months, reason) = game_string::written(m, |out| MONTHS.target().call(m, [c.addr(), p.addr(), out]))?;
        let duration = format_text(m, c"CUL_TIME_MONTHS", [(c"MONTHS", Integer(months as i32)), (c"REASON", Text(&reason))])?;
        text([price.as_bytes(), b" ", duration.as_bytes()].concat())?
    } else {
        GameText::empty()
    };
    Ok(Tip::new(main, text(cost.modifiers)?))
}

fn province_action(m: &Memory, ctx: &Ctx, f: RebelFaction, p: Province, kind: Kind, cores: &[expansion::Core]) -> GResult<Action> {
    let province = ProvinceId::new(p.id(m)? as u32).ok_or_else(|| "invalid rebel target".to_owned())?;
    let country = ctx.country.addr();
    let (key, tip, enabled) = match kind {
        Kind::BuildCore => {
            let core = cores.iter().find(|core| core.id == province);
            let (tip, enabled) = if let Some(core) = core {
                let enabled = core.build.command.is_some() && core.points <= ctx.country.power(m)?;
                (Tip::new(core.build.title.clone(), core.build.detail.clone()), enabled)
            } else {
                let (_, why) = game_string::written(m, |out| {
                    let check = [p.addr(), out, CORE_FLAGS];
                    CAN_CORE.target().call(m, [country, check.as_ptr() as usize])
                })?;
                (Tip::from(text(why)?), can_core(m, ctx, p)?)
            };
            (c"CV_BUILD_CORE_IN", tip, enabled)
        }
        Kind::SendMissionary => {
            let enabled = missionaries::MAY_SEND.call(m, [country, p.addr()])? as u8 != 0;
            let mut months = 0i32;
            let (_, why) = game_string::written(m, |out| {
                if enabled {
                    DURATION.target().call(m, [country, &raw mut months as usize, p.addr(), out, 0])
                } else {
                    missionaries::WHY_NOT.call(m, [country, out, p.addr()])
                }
            })?;
            (c"CV_SEND_MISSIONARY", Tip::from(text(why)?), enabled)
        }
        Kind::ChangeCulture => (c"CV_CHANGE_CULTURE_IN", conversion_tip(m, ctx, p)?, can_convert(m, ctx, p)?),
        _ => return Err("unexpected rebel province action".to_owned().into()),
    };
    let mut row = Action::new(kind, tip);
    row.label = format_text(m, key, [(c"PROVINCE", Text(province_name(m, p)?.as_bytes()))])?;
    row.province = Some(province);
    let owner = p.owner(m)?;
    // Home can now belong to a subject. Missionaries carry both tags.
    if enabled && (owner == ctx.player || kind == Kind::SendMissionary) {
        row.enable(m, f, owner, 0)?;
    }
    Ok(row)
}

pub(super) fn capture(
    m: &Memory,
    ctx: &Ctx,
    f: RebelFaction,
    targets: &[Province],
    effects: &GameText,
    emperor: bool,
    cores: &[expansion::Core],
) -> GResult<Box<[Action]>> {
    let kind = f.r#type(m)?.ok_or_else(|| "missing rebel type".to_owned())?;
    let mut rows = Vec::new();
    let refusal = refusal(m, ctx.player, f, kind)?;
    let mut accept = Action::new(Kind::AcceptDemands, Tip::default());
    if let Some(why) = refusal {
        accept.choice.title = why;
    } else {
        accept.choice.title = stability::with_absolutism(m, ctx, DEMANDS_TOKEN, effects.as_bytes())?;
        accept.enable(m, f, ctx.player, 0)?;
    }
    rows.push(accept);
    if shows_stability(m, kind)? {
        let boost = stability::boost(m, ctx)?;
        let mut row = Action::new(Kind::Stability, Tip::new(boost.title, boost.detail));
        if boost.command.is_some() {
            row.enable(m, f, ctx.player, 0)?;
        }
        rows.push(row);
    }
    rows.push(harsh(m, ctx, f)?);
    if emperor {
        rows.push(provoke(m, ctx, f)?);
    }
    for action in [Kind::BuildCore, Kind::SendMissionary, Kind::ChangeCulture] {
        for &p in targets {
            if offered(m, ctx, f, kind, p, action)? {
                rows.push(province_action(m, ctx, f, p, action, cores)?);
            }
        }
    }
    Ok(rows.into_boxed_slice())
}
