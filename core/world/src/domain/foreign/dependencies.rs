use super::{countries::name, len, rows, subjects::*, text, Choice, Command, GameText};
use crate::{
    commands::movement,
    country,
    domain::{CheckedCall, ConfirmPrompt, Tip, MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE},
    modifiers, Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions, SubjectType},
    points::{GameFunction, Point},
};
const COMMAND_INDEX: usize = 0x68;
const SPRITE: usize = SubjectType::SUBJECT_SPRITE;
const TAX: usize = SubjectType::TAX;
const TARIFF: usize = SubjectType::TARIFFS;
const RATE: usize = Country::TARIFF_RATE;
const SPECIAL: usize = OVERLORD_VALID;
const FLAGS: usize = ONGOING_BITS;
const BONUS: usize = 0x233e180;
static INCOME: CheckedCall<2> = CheckedCall::direct(0xf6042a, "e8 e1 93 3d ff", "subject tax payment");
static TARIFF_INCOME: CheckedCall<4> = CheckedCall::direct(0xf60860, "e8 8b 95 46 ff", "tariff payment");
static EFFICIENCY: CheckedCall<4> = CheckedCall::direct(0xf5e205, "e8 46 aa 46 ff", "tariff efficiency");
const FOCUS: usize = Country::MILITARY_FOCUS;
const FOCUS_NAMES: usize = 0x1fd6ab0;
const FOCUS_END: usize = 0x1fd6b70;
const MAKE: GameFunction<4> = GameFunction::at(0xaf3860);
const DESTROY: GameFunction<2> = GameFunction::at(0xa7180);
const CLASS: usize = 0x1c3a650;
const SIZE: usize = 0xa0;
pub(in crate::domain) const CONQUEST_OF_PARADISE: usize = 0x233ff60;
mod companies;
pub(super) use companies::promotion_command;
pub use companies::Company;
mod details;
pub(super) mod picker;
pub use picker::SubjectOption;
pub(super) mod values;
pub use details::Government;
use std::ffi::{CStr, CString};
pub(in crate::domain) use values::EL_DORADO;
const FOCUS_ALLOWED: GameFunction<1> = GameFunction::at(0x975360);
const FOCUS_TITLE: GameFunction<2> = GameFunction::at(0xf4e510);
const FOCUS_DESC: GameFunction<3> = GameFunction::at(0xf4e620);
const TRIBUTE_DESC: GameFunction<2> = GameFunction::at(0xb1b750);
const REFRESH_CANCEL: GameFunction<1> = GameFunction::at(0xaf4030);
const COMMAND_TITLE: GameFunction<2> = GameFunction::at(0xaf3910);
const DESCRIPTION: usize = 0x18;
pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(FOCUS_ALLOWED, "40 53 48 83 ec 20 83 f9 05 77 57 48 63 c1 48 8d", "military focus availability"),
        Point::keep(FOCUS_TITLE, "40 53 48 83 ec 20 48 8b d9 83 fa 05 0f 87 ca 00", "military focus name"),
        Point::keep(FOCUS_DESC, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "military focus description"),
        Point::keep(TRIBUTE_DESC, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10 55", "tribute details"),
        Point::keep(REFRESH_CANCEL, "48 89 5c 24 08 57 48 83 ec 20 48 8b 41 58 48 8b", "refresh subject command cancellation"),
        Point::keep(COMMAND_TITLE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48", "localized subject command title"),
        Point::keep(0xf5c644, "ff 50 18", "subject interaction tooltip body").uses(&[DESCRIPTION]),
        Point::keep(0xf4faf5, "44 38 a0 4f 01 00 00", "subject accepts a group focus").uses(&[SubjectType::FOCUS_ALL]),
        Point::keep(0xf667e2, "80 3d 77 97 3d 01 00 74 0d 80 3d e4 96 3d 01 00", "Conquest of Paradise allows playing a released colony")
            .uses(&[CONQUEST_OF_PARADISE, crate::domain::development::DLC_DISABLED]),
        Point::keep(0xaf38cd, "c7 43 68 ff ff ff ff", "interaction command index").uses(&[COMMAND_INDEX]),
        INCOME.point(),
        TARIFF_INCOME.point(),
        EFFICIENCY.point(),
        Point::keep(0xf5dc59, "49 8d 96 b8 00 00 00", "subject type sprite key").uses(&[SPRITE]),
        Point::keep(0xf60415, "44 39 a9 70 01 00 00", "tax paying subject type").uses(&[TAX]),
        Point::keep(0xf6042f, "44 38 a3 f7 18 00 00 74 3d f6 43 78 10 74 37 8b 05 3c dd 3d 01", "subject tax adjustment").uses(&[SPECIAL, FLAGS, BONUS]),
        Point::keep(0xf5e1cc, "80 b8 1d 01 00 00 00", "subject pays tariffs").uses(&[TARIFF]),
        Point::keep(0xf60846, "8b 83 d0 24 00 00", "subject tariff rate").uses(&[RATE]),
        Point::keep(0x2b28e0, "8b 41 58 4e 8b 04 c2 41 89 80 64 28 00 00", "apply military focus").uses(&[FOCUS]),
        Point::keep(0xf59b8b, "48 8d 1d 1e cf 07 01 41 8b ff 4c 8d 35 d4 cf 07 01", "military focus controls in command order").uses(&[FOCUS_NAMES, FOCUS_END]),
        Point::keep(0xf59c71, "c7 40 44 17 30 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 f1 a9 cf 00 48 89 03 48 89 4b 50 89 53 58", "subject focus command"),
        Point::keep(0x2b291d, "ba 18 30 00 00 48 8d 5f 50 48 8b ce e8 52 69 45 01", "subject focus country token").uses(&[SUBJECT_COUNTRY_TOKEN as usize]),
        Point::keep(0x2b294d, "8b 5f 58 ba 19 30 00 00 48 8b ce e8 23 69 45 01", "subject focus selection token").uses(&[0x3019]),
        Point::keep(0x2b2b5d, "83 79 58 05 77 03 b0 01 c3", "subject focus range"),
        Point::keep(MAKE, "48 89 4c 24 08 53 48 83 ec 20 48 8b d9 c7 41 08 65 01 00 00 c6 41 10 00", "construct a subject interaction for its conditions"),
        Point::keep(0xaf38aa, "48 8d 05 9f 6d 14 01 48 89 03", "subject command class").uses(&[CLASS]),
        Point::keep(0xaf38ed, "48 89 93 98 00 00 00 48 8b cb e8 34 07 00 00", "initialize cancellation from the active interaction"),
        Point::keep(0xf64b63, "e8 08 f3 b8 ff", "subject panel eligibility"),
        Point::method(CLASS, 0, DESTROY.rva(), "subject command destructor"),
        Point::keep(DESTROY, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 8b da 48 83 c1 70 e8 c8 e4 fe ff", "destroy a subject command"),
        Point::keep(0xa71ab, "f6 c3 01 74 0d ba a0 00 00 00", "subject command size and deleting flag").uses(&[SIZE]),
    ];
    points.extend(values::points());
    points.extend(companies::points());
    points.extend(details::points());
    points.extend(picker::points());
    points
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subjects {
    pub buttons: Box<[super::ButtonTip]>,
    pub actor_name: GameText,
    pub title: GameText,
    pub has_overlord: bool,
    pub has_subjects_or_companies: bool,
    pub overlord: Option<OverlordInfo>,
    pub info: values::Info,
    pub can_set_mil_focus: bool,
    pub may_release_colony: bool,
    pub focus: Box<[Focus]>,
    pub entries: Box<[Subject]>,
    pub companies: Box<[Company]>,
    pub selected: Option<Tag>,
    pub details: Option<details::Details>,
    pub interactions: Box<[Interaction]>,
    pub tribute: Box<[Choice]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlordInfo {
    pub title: GameText,
    pub liberty: Metric,
    pub tribute: Option<GameText>,
    pub interactions: GameText,
    pub ongoing: Box<[Ongoing]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub button: GameText,
    pub allowed: bool,
    pub choice: Choice,
    pub all: Box<[Command]>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metric {
    pub label: GameText,
    pub tip: Tip,
}
impl Metric {
    fn bytes(&self) -> usize {
        len(&self.label) + self.tip.bytes()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Subject {
    pub tag: Tag,
    pub customize: Option<GameText>,
    pub name: GameText,
    pub kind: GameText,
    pub sprite: GameText,
    pub provinces: GameText,
    pub tip: Tip,
    pub relation: i16,
    pub opinion: Metric,
    pub troops: i32,
    pub army: Metric,
    pub income: i32,
    pub payment: Metric,
    pub efficiency_sort: i32,
    pub tariff: Option<Metric>,
    pub liberty: i32,
    pub desire: Metric,
    pub focus: i32,
    pub show_mil_focus: bool,
    pub focus_tip: Tip,
    pub isolationism_frame: Option<i32>,
    pub tribute_frame: Option<i32>,
    pub tribute_tip: Tip,
    pub treasure_fleet: Option<i32>,
    pub bonus: Option<Tip>,
    pub bonus_active: bool,
    pub bonus_sort: i32,
    pub trade_power: i32,
    pub ongoing: Box<[Ongoing]>,
    pub release: Option<Colony>,
    accepts_focus: bool,
    owned: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ongoing {
    pub token: u32,
    pub name: GameText,
    pub sprite: GameText,
    pub tip: Tip,
}
impl Ongoing {
    fn bytes(&self) -> usize {
        len(&self.name) + len(&self.sprite) + self.tip.bytes()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colony {
    pub tooltip: GameText,
    pub confirm: Option<ConfirmPrompt>,
    pub can_play: bool,
}

pub(super) fn can_play(m: &Memory) -> GResult<bool> {
    Ok(m.u8(m.at(CONQUEST_OF_PARADISE))? != 0 && m.u8(m.at(crate::domain::development::DLC_DISABLED))? == 0)
}

fn liberation(m: &Memory, ctx: &Ctx, colony: Country) -> GResult<ConfirmPrompt> {
    let map = crate::province_array(m, ctx.world)?;
    let owned = colony.owned(m)?;
    let count = eu4_harmony_core_native::containers::bounded(colony.owned_count(m)?, map.count)?;
    let mut list = Vec::new();
    // The game prefixes the first province with a space and follows the country's own order.
    for index in 0..count {
        let p = map.get(m.u32(owned + index * 4)? as usize).ok_or_else(|| "missing colonial province".to_string())?;
        let g = p.geometry(m)?.ok_or_else(|| "missing colonial province name".to_string())?;
        list.extend_from_slice(if list.is_empty() { b" " } else { b", " });
        list.extend(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?);
        if list.len() > crate::economy::MAX_GAME_TEXT_BYTES {
            return Err("colony province list too long".to_string().into());
        }
    }
    Ok(ConfirmPrompt {
        title: text(game_string::localized(m, c"LIBERATE_COLONY".as_ptr() as usize)?)?,
        body: text(game_string::localized_with(m, c"LIBERATE_COLONY_DESC".as_ptr() as usize, &[(c"COUNTRY", name(m, colony)?.as_bytes()), (c"LIST", &list)])?)?,
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvinceChoice {
    pub id: u32,
    pub name: GameText,
    pub choice: Choice,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InteractionAction {
    Direct(Option<Command>),
    Customize,
    Provinces(Box<[ProvinceChoice]>),
    Dialog(Box<[SubjectOption]>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interaction {
    pub action: InteractionAction,
    pub token: u32,
    pub name: GameText,
    pub ongoing_capable: bool,
    pub sprite: GameText,
    pub tip: Tip,
    pub can: bool,
}
impl Subjects {
    pub(super) fn bytes(&self) -> usize {
        rows(&self.buttons, |t| len(&t.main))
            + len(&self.actor_name)
            + len(&self.title)
            + self.info.bytes()
            + self
                .overlord
                .as_ref()
                .map_or(0, |o| len(&o.title) + o.liberty.bytes() + o.tribute.as_ref().map_or(0, len) + len(&o.interactions) + rows(&o.ongoing, Ongoing::bytes))
            + self.details.as_ref().map_or(0, details::Details::bytes)
            + rows(&self.focus, |f| len(&f.button) + f.choice.bytes() + rows(&f.all, Command::bytes))
            + rows(&self.companies, Company::bytes)
            + rows(&self.entries, |s| {
                len(&s.name)
                    + len(&s.kind)
                    + len(&s.sprite)
                    + len(&s.provinces)
                    + s.customize.as_ref().map_or(0, len)
                    + s.tip.bytes()
                    + s.opinion.bytes()
                    + s.army.bytes()
                    + s.payment.bytes()
                    + s.desire.bytes()
                    + s.tariff.as_ref().map_or(0, Metric::bytes)
                    + s.focus_tip.bytes()
                    + s.tribute_tip.bytes()
                    + s.bonus.as_ref().map_or(0, Tip::bytes)
                    + rows(&s.ongoing, Ongoing::bytes)
                    + s.release.as_ref().map_or(0, |c| len(&c.tooltip) + c.confirm.as_ref().map_or(0, ConfirmPrompt::bytes))
            })
            + rows(&self.interactions, |i| {
                len(&i.name)
                    + len(&i.sprite)
                    + i.tip.bytes()
                    + match &i.action {
                        InteractionAction::Direct(command) => command.as_ref().map_or(0, Command::bytes),
                        InteractionAction::Customize => 0,
                        InteractionAction::Provinces(p) => rows(p, |e| len(&e.name) + e.choice.bytes()),
                        InteractionAction::Dialog(p) => rows(p, SubjectOption::bytes),
                    }
            })
            + rows(&self.tribute, Choice::bytes)
    }
}
fn local(m: &Memory, key: &CStr) -> GResult<GameText> {
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn localized(m: &Memory, key: &CStr, args: &[(&CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, args)?)
}
fn yellow(title: &GameText, end: &[u8]) -> GResult<GameText> {
    text([b"\xa7Y".as_slice(), title.as_bytes(), b"\xa7!", end].concat())
}
fn dlc(m: &Memory, switch: usize) -> GResult<bool> {
    Ok(movement::SETTING.call(m, [m.at(switch)])? as u8 != 0)
}
fn sprite(key: &str) -> GResult<GameText> {
    text(format!("GFX_{key}_button_icon"))
}
fn written(m: &Memory, f: impl FnOnce(usize) -> eu4_harmony_core_base::Result<usize>) -> GResult<GameText> {
    text(game_string::written(m, f)?.1)
}
fn with_command<T>(m: &Memory, actor: Tag, tag: Tag, object: usize, f: impl FnOnce(usize) -> GResult<T>) -> GResult<T> {
    let mut storage = [0u64; SIZE / 8];
    let at = storage.as_mut_ptr() as usize;
    if MAKE.call(m, [at, object, actor.0 as usize, tag.0 as usize])? != at {
        return Err("invalid subject command".to_string().into());
    }
    let result = (|| {
        REFRESH_CANCEL.call(m, [at])?;
        f(at)
    })();
    DESTROY.call(m, [at, 0])?;
    result
}
fn description(m: &Memory, object: usize, at: usize) -> GResult<GameText> {
    written(m, |out| m.call(m.vslot(object, DESCRIPTION)?, &[object, out, at]))
}
fn active(m: &Memory, actor: Tag, tag: Tag, c: Country) -> GResult<Box<[Ongoing]>> {
    let mut rows = Vec::new();
    for i in INTERACTIONS {
        let object = object(m, i)?;
        if ongoing(m, c, object)? {
            let name = written(m, |out| m.call(m.vslot(object, NAME)?, &[object, out]))?;
            let body = with_command(m, actor, tag, object, |at| description(m, object, at))?;
            rows.push(Ongoing { token: i.token, sprite: sprite(i.key)?, tip: Tip::new(yellow(&name, b"")?, body), name });
        }
    }
    Ok(rows.into())
}
// Only the open picker needs the list. The interaction's command check
// runs with the same index that will be written to the order.
fn provinces(m: &Memory, ctx: &Ctx, tag: Tag, i: &super::subjects::Interaction, at: usize) -> GResult<Box<[ProvinceChoice]>> {
    let map = crate::province_array(m, ctx.world)?;
    let mut entries = Vec::new();
    for index in 1..map.count {
        let Some(p) = map.get(index) else { continue };
        let owner = p.owner(m)?;
        let valid = match i.key {
            "grant_province" => owner == ctx.player,
            "grant_core_claim" => {
                owner != ctx.player
                    && owner != tag
                    && owner.normal()
                    && (p.cores().read(m, 32768)?.contains(&ctx.player) || p.claims().read(m, 32768)?.contains(&ctx.player))
            }
            _ => owner == tag,
        };
        if !valid {
            continue;
        }
        let id = index as u32;
        m.write(at + COMMAND_INDEX, &id.to_le_bytes())?;
        if CHECK.call(m, [at, 0])? as u8 == 0 {
            continue;
        }
        let body = description(m, object(m, i)?, at)?;
        let name = if let Some(g) = p.geometry(m)? {
            text(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?)?
        } else {
            text(id.to_string())?
        };
        let choice = Choice { tooltip: body, command: Some(Command::subject(ctx.player, tag, command(ctx, tag, i, false, None, Some(id)))?) };
        entries.push(ProvinceChoice { id, name, choice });
    }
    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    Ok(entries.into())
}

fn options(m: &Memory, ctx: &Ctx, tag: Tag, c: Country, picker: Option<u32>) -> GResult<Vec<Interaction>> {
    let mut interactions = Vec::new();
    for i in INTERACTIONS {
        let object = object(m, i)?;
        if !offered(m, ctx, c, object)? {
            continue;
        }
        let active = ongoing(m, c, object)?;
        interactions.push(with_command(m, ctx.player, tag, object, |at| {
            let name = written(m, |out| COMMAND_TITLE.call(m, [at, out]))?;
            let tip = Tip::new(yellow(&name, b"")?, description(m, object, at)?);
            let can = CHECK.call(m, [at, 0])? as u8 != 0;
            let open = can && picker == Some(i.token);
            let action = match i.key {
                "grant_province" | "grant_core_claim" | "fortify_march" | "return_land" | "seize_territory" => {
                    InteractionAction::Provinces(if open { provinces(m, ctx, tag, i, at)? } else { Box::default() })
                }
                "customize_subject" => InteractionAction::Customize,
                "start_colonial_war" | "change_colonial_type" | "upgrade_subject_type" => {
                    InteractionAction::Dialog(if open { picker::read(m, ctx, tag, i, at)? } else { Box::default() })
                }
                _ => InteractionAction::Direct(if can { Some(Command::subject(ctx.player, tag, command(ctx, tag, i, active, None, None))?) } else { None }),
            };
            let ongoing_capable = m.call(m.vslot(object, ONGOING)?, &[object])? as i32 != 0;
            Ok(Interaction { token: i.token, name, ongoing_capable, can, action, tip, sprite: sprite(i.key)? })
        })?);
    }
    sort_interactions(&mut interactions);
    Ok(interactions)
}

fn sort_interactions(rows: &mut [Interaction]) {
    rows.sort_by(|a, b| b.ongoing_capable.cmp(&a.ongoing_capable).then_with(|| a.name.cmp(&b.name)));
}

fn tribute_tooltip(main: &[u8], body: &[u8]) -> Vec<u8> {
    if body.is_empty() {
        main.to_vec()
    } else {
        [main, b"\n", body].concat()
    }
}

fn tributes(m: &Memory, ctx: &Ctx, tag: Tag, c: Country) -> GResult<Vec<Choice>> {
    let mut choices = Vec::new();
    if can_send_tribute(m, tag, c)? {
        let current = m.u8(c.addr() + COUNTRY_TRIBUTE_TYPE)?;
        for code in 0..=5 {
            let kind = tribute_from_code(code).unwrap();
            let tribute = SubjectTribute::new(m, tag, kind);
            let at = std::ptr::addr_of!(tribute) as usize;
            let mut amount = 0i32;
            TRIBUTE_AMOUNT.call(m, [at, std::ptr::addr_of_mut!(amount) as usize])?;
            let title = written(m, |out| TRIBUTE_TYPE_NAME.call(m, [at, out]))?;
            let main = localized(m, c"DEMAND_TRIBUTE_TYPE", &[(c"TYPE", title.as_bytes())])?;
            let body = written(m, |out| TRIBUTE_DESC.call(m, [at, out]))?;
            let blocked = TRIBUTE_BLOCKED.call(m, [at, 0])?;
            let tip = tribute_tooltip(main.as_bytes(), body.as_bytes());
            choices.push(Choice {
                tooltip: text(tip)?,
                command: if current != code && blocked as u8 == 0 && (code == 0 || amount > 0) {
                    Some(Command::subject(ctx.player, tag, set_tribute_written(tag, kind))?)
                } else {
                    None
                },
            });
        }
    }
    Ok(choices)
}

fn focuses(m: &Memory, ctx: &Ctx, s: &Subjects) -> GResult<Box<[Focus]>> {
    let key = crate::commands::type_name(m, 0x3019).ok_or_else(|| "unknown military focus key".to_string())?;
    let selected = s.entries.iter().find(|e| Some(e.tag) == s.selected);
    let mut choices = Vec::new();
    for code in 0..(FOCUS_END - FOCUS_NAMES) / game_string::OBJECT {
        let allowed = FOCUS_ALLOWED.call(m, [code])? as u8 != 0;
        let button = text(game_string::read(m, m.at(FOCUS_NAMES) + code * game_string::OBJECT)?)?;
        let title = if code == 5 { local(m, c"MIL_FOCUS_SIEGE")? } else { written(m, |out| FOCUS_TITLE.call(m, [out, code]))? };
        let body = written(m, |out| FOCUS_DESC.call(m, [out, code, 0]))?;
        let tooltip = text([yellow(&title, b"\n")?.as_bytes(), body.as_bytes()].concat())?;
        let order = |entry: &Subject| {
            let command = crate::commands::write(
                "set_subject_military_focus",
                crate::commands::Block::new().tag("subject_country", entry.tag.letters()).word(&key, code),
            );
            Command::subject(ctx.player, entry.tag, command)
        };
        let command = selected.filter(|e| allowed && e.owned > 0 && e.focus != code as i32).map(order).transpose()?;
        let all = s.entries.iter().filter(|e| s.can_set_mil_focus && allowed && e.accepts_focus).map(order).collect::<GResult<Vec<_>>>()?;
        choices.push(Focus { button, allowed, choice: Choice { tooltip, command }, all: all.into() });
    }
    Ok(choices.into())
}

pub(super) fn read(m: &Memory, ctx: &Ctx, requested: Option<Tag>, picker: Option<u32>) -> GResult<Subjects> {
    let lord = ctx.country.overlord(m)?;
    let mut s = Subjects {
        actor_name: name(m, ctx.country)?,
        buttons: super::button_tips(
            m,
            &[
                (c"sort_subjects_button", "SUBJECT_SORT_TYPE"),
                (c"sort_name_button", "SUBJECT_SORT_NAME"),
                (c"sort_income_button", "SUBJECT_SORT_INCOME"),
                (c"sort_tariff_button", "SUBJECT_SORT_EFFICIENCY"),
                (c"sort_bonus_button", "SUBJECT_SORT_BONUS"),
                (c"sort_liberty_desire_button", "SUBJECT_SORT_BREAK"),
                (c"sort_armysize_button", "SUBJECT_SORT_ARMY"),
                (c"sort_tradepower_button", "SUBJECT_SORT_TRADE"),
                (c"sort_relation_button", "SUBJECT_SORT_OPINION"),
            ],
        )?,
        title: local(m, c"HEADER_SUBJECTS")?,
        has_overlord: lord.valid(),
        can_set_mil_focus: dlc(m, movement::AUTO)?,
        ..Default::default()
    };
    if s.has_overlord {
        s.overlord = Some(values::overlord(m, ctx, lord)?)
    }
    let (may, why) = game_string::written(m, |out| MAY_RELEASE.call(m, [ctx.country.addr(), out]))?;
    let may = may as u8 != 0;
    let mut entries = Vec::new();
    let mut totals = values::Totals::default();
    let army = values::army(m, ctx.country)?;
    for tag in ctx.country.subjects().read(m, 32768)? {
        let c = country(m, ctx, tag)?;
        if c.overlord(m)? != ctx.player {
            continue;
        }
        let Some(kind) = SubjectType::from_addr(functions::SUBJECT_TYPE.call(m, [c.addr()])?) else { continue };
        let mut entry = values::entry(m, ctx, c, tag, kind, s.can_set_mil_focus, &army)?;
        totals.add(m, c, kind)?;
        if kind.can_release_and_play(m)? {
            entry.release = Some(Colony {
                tooltip: if may { local(m, c"SUBJECT_RELEASE_COLONY")? } else { text(&why)? },
                confirm: if may { Some(liberation(m, ctx, c)?) } else { None },
                can_play: can_play(m)?,
            });
        }
        if Some(tag) == requested {
            s.selected = requested;
            s.details = Some(details::capture(m, ctx, c, &entry)?);
            s.interactions = options(m, ctx, tag, c, picker)?.into();
            s.tribute = tributes(m, ctx, tag, c)?.into();
        }
        entries.push(entry);
    }
    s.companies = companies::read(m, ctx)?;
    s.has_subjects_or_companies = !entries.is_empty() || !s.companies.is_empty();
    s.may_release_colony = may && entries.iter().any(|e| e.release.is_some());
    s.entries = entries.into();
    s.focus = focuses(m, ctx, &s)?;
    s.info = totals.info(m, ctx, may, &why)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orleans_interactions_group_ongoing_actions_before_other_titles() {
        let names = [
            "Enable Divert Trade",
            "Enable Embargo Rivals",
            "Enable Scutage",
            "Allow Settlement Growth",
            "Block Settlement Growth",
            "Conscript General",
            "Contribute to Capital",
            "Grant Administrative Autonomy",
            "Grant Core/Claim",
            "Grant Province",
            "Knowledge Sharing",
            "Pay Off Debt",
            "Placate Local Rulers",
            "Request Extra Levies",
            "Return Land",
            "Seize Court Resources",
        ];
        let mut actions = names
            .iter()
            .enumerate()
            .rev()
            .map(|(index, name)| Interaction {
                name: text(name).unwrap(),
                token: index as u32,
                ongoing_capable: index < 3,
                action: InteractionAction::Direct(None),
                can: matches!(index, 0..=2 | 4 | 6 | 8 | 9 | 12),
                sprite: GameText::default(),
                tip: Tip::default(),
            })
            .collect::<Vec<_>>();
        sort_interactions(&mut actions);
        assert!(actions.iter().zip(names).all(|(row, name)| row.name.as_bytes() == name.as_bytes()));
    }

    #[test]
    fn tribute_tooltip_omits_trailing_newline_when_body_is_empty() {
        assert_eq!(tribute_tooltip(b"Demand \xa7Ynothing\xa7! as Tribute.", b""), b"Demand \xa7Ynothing\xa7! as Tribute.");
        assert_eq!(tribute_tooltip(b"Demand \xa7YCash\xa7! as Tribute.", b"Yearly amount."), b"Demand \xa7YCash\xa7! as Tribute.\nYearly amount.");
    }
}
