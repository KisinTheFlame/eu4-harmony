use super::{countries::name, len, rows, subjects::*, text, Choice, Command, GameText};
use crate::{
    commands::movement,
    country,
    domain::{CheckedCall, ConfirmPrompt, MapUnitKind, MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE},
    modifiers, Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions, SubjectType},
    points::{GameFunction, Point},
};
const COMMAND_INDEX: usize = 0x68;
const SPRITE: usize = 0xb8;
const TAX: usize = 0x170;
const TARIFF: usize = 0x11d;
const RATE: usize = 0x24d0;
const SPECIAL: usize = 0x18f7;
const FLAGS: usize = 0x78;
const BONUS: usize = 0x233e180;
static INCOME: CheckedCall<2> = CheckedCall::direct(0xf6042a, "e8 e1 93 3d ff", "subject tax payment");
static TARIFF_INCOME: CheckedCall<4> = CheckedCall::direct(0xf60860, "e8 8b 95 46 ff", "tariff payment");
static EFFICIENCY: CheckedCall<4> = CheckedCall::direct(0xf5e205, "e8 46 aa 46 ff", "tariff efficiency");
const FOCUS: usize = 0x2864;
const FOCUS_NAMES: usize = 0x1fd6ab0;
const FOCUS_END: usize = 0x1fd6b70;
const MAKE: GameFunction<4> = GameFunction::at(0xaf3860);
const DESTROY: GameFunction<2> = GameFunction::at(0xa7180);
const CLASS: usize = 0x1c3a650;
const SIZE: usize = 0xa0;
pub(in crate::domain) const CONQUEST_OF_PARADISE: usize = 0x233ff60;
pub(super) fn points() -> Vec<Point> {
    vec![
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
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subjects {
    pub buttons: Box<[super::ButtonTip]>,
    pub focus: Box<[Focus]>,
    pub entries: Box<[Subject]>,
    pub selected: Option<Tag>,
    pub interactions: Box<[Interaction]>,
    pub tribute: Box<[Choice]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub button: GameText,
    pub active: bool,
    pub choice: Choice,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    pub focus: i32,
    pub relation: i16,
    pub tag: Tag,
    pub name: GameText,
    pub kind: GameText,
    pub sprite: GameText,
    pub income: i32,
    pub tariff: Option<i32>,
    pub provinces: GameText,
    pub relation_label: GameText,
    pub troop_label: GameText,
    pub income_label: GameText,
    pub tariff_label: GameText,
    pub liberty_label: GameText,
    pub liberty: i32,
    pub breakdown: GameText,
    pub troops: usize,
    pub release: Option<Colony>,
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
pub struct Interaction {
    pub provinces: Option<Box<[ProvinceChoice]>>,
    pub token: u32,
    pub name: GameText,
    pub active: bool,
    pub choice: Choice,
}
impl Subjects {
    pub(super) fn bytes(&self) -> usize {
        rows(&self.buttons, |t| len(&t.main))
            + rows(&self.focus, |f| len(&f.button) + f.choice.bytes())
            + rows(&self.entries, |s| {
                len(&s.name)
                    + len(&s.kind)
                    + len(&s.sprite)
                    + len(&s.provinces)
                    + len(&s.relation_label)
                    + len(&s.troop_label)
                    + len(&s.income_label)
                    + len(&s.tariff_label)
                    + len(&s.liberty_label)
                    + len(&s.breakdown)
                    + s.release.as_ref().map_or(0, |choice| len(&choice.tooltip) + choice.confirm.as_ref().map_or(0, ConfirmPrompt::bytes))
            })
            + rows(&self.interactions, |i| len(&i.name) + i.choice.bytes() + i.provinces.as_ref().map_or(0, |p| rows(p, |e| len(&e.name) + e.choice.bytes())))
            + rows(&self.tribute, Choice::bytes)
    }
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
        let (_, why) = game_string::written(m, |out| CHECK.call(m, [at, out]))?;
        let name = if let Some(g) = p.geometry(m)? {
            text(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?)?
        } else {
            text(id.to_string())?
        };
        let choice = Choice {
            tooltip: if why.is_empty() { name.clone() } else { text(why)? },
            command: Some(Command::subject(ctx.player, tag, command(ctx, tag, i, false, None, Some(id)))?),
        };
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
        let name = text(game_string::written(m, |s| m.call(m.vslot(object, NAME)?, &[object, s]))?.1)?;
        // The same temporary as the native selected-subject panel. Flag zero
        // releases both strings without freeing our stack storage.
        let mut storage = [0u64; SIZE / 8];
        let at = storage.as_mut_ptr() as usize;
        if MAKE.call(m, [at, object, ctx.player.0 as usize, tag.0 as usize])? != at {
            return Err("invalid subject command".to_string().into());
        }
        let check = game_string::written(m, |s| CHECK.call(m, [at, s]));
        let indexed = matches!(i.key, "grant_province" | "grant_core_claim" | "fortify_march" | "return_land" | "seize_territory");
        let candidates = if indexed && picker == Some(i.token) { Some(provinces(m, ctx, tag, i, at)) } else { None };
        DESTROY.call(m, [at, 0])?;
        let (can, why) = check?;
        let needs_selection = indexed || matches!(i.key, "start_colonial_war" | "customize_subject" | "change_colonial_type" | "upgrade_subject_type");
        let provinces = if indexed { Some(candidates.transpose()?.unwrap_or_default()) } else { None };
        let choice = Choice {
            tooltip: if why.is_empty() { name.clone() } else { text(why)? },
            command: if can as u8 != 0 && !needs_selection { Some(Command::subject(ctx.player, tag, command(ctx, tag, i, active, None, None))?) } else { None },
        };
        interactions.push(Interaction { provinces, token: i.token, name, active, choice });
    }
    Ok(interactions)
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
            let mut tip = game_string::written(m, |out| TRIBUTE_TYPE_NAME.call(m, [at, out]))?.1;
            let (blocked, why) = game_string::written(m, |out| TRIBUTE_BLOCKED.call(m, [at, out]))?;
            tip.extend_from_slice(format!(" {:.2}\n", amount as f64 / 1000.0).as_bytes());
            tip.extend(why);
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
pub(super) fn read(m: &Memory, ctx: &Ctx, requested: Option<Tag>, picker: Option<u32>) -> GResult<Subjects> {
    let mut entries = Vec::new();
    let mut interactions = Vec::new();
    let mut tribute = Vec::new();
    let mut selected = None;
    let mut focus = Vec::new();
    for tag in ctx.country.subjects().read(m, 32768)? {
        let c = country(m, ctx, tag)?;
        if c.overlord(m)? != ctx.player {
            continue;
        }
        let Some(kind) = SubjectType::from_addr(functions::SUBJECT_TYPE.call(m, [c.addr()])?) else { continue };
        let release = if m.u8(kind.addr() + CAN_RELEASE_AND_PLAY)? != 0 {
            let (may, tip) = game_string::written(m, |out| MAY_RELEASE.call(m, [ctx.country.addr(), out]))?;
            Some(Colony {
                tooltip: if may as u8 != 0 { text(game_string::localized(m, c"SUBJECT_RELEASE_COLONY".as_ptr() as usize)?)? } else { text(tip)? },
                confirm: if may as u8 != 0 { Some(liberation(m, ctx, c)?) } else { None },
                can_play: can_play(m)?,
            })
        } else {
            None
        };
        let sprite = text(game_string::read(m, kind.addr() + SPRITE)?)?;
        let mut income = 0i32;
        if m.i32(kind.addr() + TAX)? > 0 {
            INCOME.target().call(m, [c.addr(), std::ptr::addr_of_mut!(income) as usize])?;
            if m.u8(c.addr() + SPECIAL)? != 0 && m.u8(c.addr() + FLAGS)? & 0x10 != 0 {
                income = (i64::from(income) * (1000 + i64::from(m.i32(m.at(BONUS))?)) / 1000) as i32;
            }
        }
        let tariff = if m.u8(kind.addr() + TARIFF)? != 0 {
            let mut efficiency = 0i32;
            EFFICIENCY.target().call(m, [ctx.country.addr(), std::ptr::addr_of_mut!(efficiency) as usize, tag.0 as usize, 0])?;
            let mut amount = 0i32;
            let rate = m.i32(c.addr() + RATE)?;
            TARIFF_INCOME.target().call(m, [c.addr(), std::ptr::addr_of_mut!(amount) as usize, 1, std::ptr::addr_of!(rate) as usize])?;
            income = income.saturating_add(amount);
            Some(efficiency.clamp(0, 1000))
        } else {
            None
        };
        let key = std::ffi::CString::new(kind.key().read(m)?).map_err(|e| e.to_string())?;
        let kind = text(game_string::localized(m, key.as_ptr() as usize)?)?;
        let mut raw = 0i32;
        let values = modifiers::values(m, c.addr())?;
        let (_, tip) = game_string::written(m, |out| LIBERTY_DESIRE.call(m, [c.addr(), std::ptr::addr_of_mut!(raw) as usize, values, out, 1, 0]))?;
        let liberty = clamp_i32(raw, MIN_LIBERTY_DESIRE.read(m)?, MAX_LIBERTY_DESIRE.read(m)?);
        let mut troops = 0;
        for unit in c.units().read(m, crate::MAX_UNITS)? {
            if movement::identity(m, unit)?.is_some_and(|id| id.kind == MapUnitKind::Army) {
                troops += unit.regiments().len(m, crate::MAX_UNITS)?;
            }
        }
        let current = m.i32(c.addr() + FOCUS)?;
        let relation = crate::domain::opinion(m, c, ctx.player)?;
        entries.push(Subject {
            provinces: text(c.owned_count(m)?.to_string())?,
            relation_label: text(relation.to_string())?,
            troop_label: text(troops.to_string())?,
            sprite,
            income,
            tariff,
            income_label: text(format!("{:.2}", income as f64 / 1000.0))?,
            tariff_label: if let Some(t) = tariff { text(format!("{:.1}%", t as f64 / 10.0))? } else { GameText::empty() },
            liberty_label: text(format!("{:.1}%", liberty as f64 / 1000.0))?,
            focus: current,
            relation,
            tag,
            kind,
            liberty,
            breakdown: text(tip)?,
            name: name(m, c)?,
            troops,
            release,
        });
        if requested == Some(tag) {
            selected = requested;
            let key = crate::commands::type_name(m, 0x3019).ok_or_else(|| "unknown military focus key".to_string())?;
            for code in 0..(FOCUS_END - FOCUS_NAMES) / game_string::OBJECT {
                let button = text(game_string::read(m, m.at(FOCUS_NAMES) + code * game_string::OBJECT)?)?;
                let written =
                    crate::commands::write("set_subject_military_focus", crate::commands::Block::new().tag("subject_country", tag.letters()).word(&key, code));
                let active = current == code as i32;
                let choice = Choice {
                    tooltip: kind_name(m, &button, &entries.last().unwrap().name)?,
                    command: if active || c.owned_count(m)? == 0 { None } else { Some(Command::subject(ctx.player, tag, written)?) },
                };
                focus.push(Focus { button, active, choice });
            }
            interactions = options(m, ctx, tag, c, picker)?;
            tribute = tributes(m, ctx, tag, c)?;
        }
    }
    let buttons = super::button_tips(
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
    )?;
    Ok(Subjects { buttons, focus: focus.into(), entries: entries.into(), selected, interactions: interactions.into(), tribute: tribute.into() })
}

fn kind_name(m: &Memory, button: &GameText, subject: &GameText) -> GResult<GameText> {
    let mode = button.as_bytes().strip_prefix(b"focus_select_button_").unwrap_or(button.as_bytes());
    let mut key = b"SUBJECT_FOCUS_".to_vec();
    key.extend_from_slice(if mode == b"no_focus" { b"NONE" } else { mode });
    key.make_ascii_uppercase();
    key.extend_from_slice(b"_DESC");
    let key = std::ffi::CString::new(key).map_err(|e| e.to_string())?;
    let mut title = game_string::localized(m, key.as_ptr() as usize)?;
    if let Some(pos) = title.windows(5).position(|w| w == b"$WHO$") {
        title.splice(pos..pos + 5, subject.as_bytes().iter().copied());
    }
    text(title)
}
