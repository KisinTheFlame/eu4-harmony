//! Faith controls whose captions, row descriptions and actions differ.
use super::*;
use crate::domain::{dialogs::hover::topbar::describe, CheckedCall};
use eu4_harmony_core_native::objects::{gui::functions::ADD_MONTHS, RouteOptions};
use std::ffi::CStr;

const HAS_SECONDARY: GameFunction<1> = GameFunction::at(0xa7b620);
const POTENTIAL_SECONDARY: GameFunction<1> = GameFunction::at(0x36dc10);
const CAN_CONVERT: GameFunction<1> = GameFunction::at(0xfd8f40);
const CONVERSION: GameFunction<4> = GameFunction::at(0x301670);
static CENTER: CheckedCall<3> = CheckedCall::direct(0xfe14f5, "e8 46 da a9 ff", "Reformation center availability");
static HIDDEN: CheckedCall<2> = CheckedCall::direct(0xfe1733, "e8 18 97 90 ff", "Hide a religion modifier");
static MODIFIER_NAME: CheckedCall<3> = CheckedCall::direct(0xfe353a, "e8 e1 77 90 ff", "Religion modifier name");
static MODIFIER_VALUE: CheckedCall<6> = CheckedCall::direct(0xfe357c, "e8 ef 36 90 ff", "Religion modifier value");
const SHOWN_MODIFIERS: usize = 2;
const SECONDARY_PRESTIGE: usize = 0x233e270;
const VALID: usize = 0x40;
const NAME: GameFunction<1> = GameFunction::at(0x24f560);
const DESCRIPTION: GameFunction<1> = GameFunction::at(0x7e5e60);
const DEITY_CONDITIONS: GameFunction<3> = GameFunction::at(0x7e5cf0);
const DEITY_FRAME: usize = 0x274;
const DEITY_MODIFIERS: usize = 0x70;
const CULT_FRAME: usize = 0x74;
const CULT_MODIFIERS: usize = 0xb0;
const ICON_NAME: usize = 0x18;
const ICON_INDEX: usize = 0x178;
const ICON_DATE: GameFunction<2> = GameFunction::at(0xfd9080);
const ICON_MONTHS: usize = 0x233e2c8;
static ICON_EFFECT: CheckedCall<7> = CheckedCall::direct(0xff0444, "e8 57 79 8f ff", "Orthodox icon effects");
static ICON_DESCRIPTION: CheckedCall<4> = CheckedCall::direct(0xff051f, "e8 3c b7 8f ff", "Orthodox icon description");
static DATE: CheckedCall<3> = CheckedCall::direct(0xff0491, "e8 9a 53 6f ff", "Icon expiration date");
const FERVOR_NAME: usize = 0x58;
const FERVOR_COST: usize = 0x68;
const FERVOR_MODIFIERS: usize = 0x78;
const FERVOR_EFFECT: GameFunction<6> = GameFunction::at(0xf1b850);
const FERVOR_LIMIT: usize = 0x233f480;
const FERVOR_GAIN: usize = 0xad;
static FERVOR_SPENDING: CheckedCall<3> = CheckedCall::direct(0xff1482, "e8 79 52 74 ff", "Fervor spending and its sources");
static FERVOR_NUMBER: CheckedCall<4> = CheckedCall::direct(0xff14cf, "e8 6c 27 71 00", "Fervor to two decimal places");
static FERVOR_BALANCE: CheckedCall<5> = CheckedCall::direct(0xff14fd, "e8 4e b5 4c 00", "Signed fervor change");
static FERVOR_SET: CheckedCall<1> = CheckedCall::direct(0xff1684, "e8 57 79 fe ff", "Fervor value effects");
const HELD_SITES: GameFunction<1> = GameFunction::at(0xa7ece0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(HAS_SECONDARY, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "Religion supports a secondary faith"),
        Point::keep(POTENTIAL_SECONDARY, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8b ec", "Potential secondary faith"),
        Point::keep(CAN_CONVERT, "83 79 20 00 0f 9f c0 c3", "Religion has conversion targets"),
        Point::keep(CONVERSION, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "Conversion eligibility and reasons"),
        CENTER.point(),
        HIDDEN.point(),
        MODIFIER_NAME.point(),
        MODIFIER_VALUE.point(),
        Point::keep(0xfe1664, "41 83 fd 02", "Maximum visible religion modifiers in a conversion row").uses(&[SHOWN_MODIFIERS]),
        Point::keep(
            0xfe1c55,
            "45 0f b6 8d 18 02 00 00 4c 8d 44 24 68 49 8b 95 30 01 00 00 48 8b 0c c8 e8 fe f9 31 ff",
            "Conversion choice passes the secondary flag",
        ),
        Point::keep(0xfe1fdc, "44 8b 05 8d c2 35 01", "Prestige cost of a secondary faith").uses(&[SECONDARY_PRESTIGE]),
        Point::keep(0xfe1bf1, "41 be 00 04 00 00", "Secondary religion effects").uses(&[Faith::SECONDARY_MODIFIERS]),
        Point::keep(0xfe22b0, "48 81 c1 a8 05 00 00", "Religion conversion effect").uses(&[Faith::CONVERSION_EFFECT]),
        Point::keep(0xfe2515, "ff 50 40", "Distinguish the empty secondary religion").uses(&[VALID]),
        Point::keep(NAME, "48 8d 41 30 c3", "Deity or cult name"),
        Point::keep(DESCRIPTION, "48 8d 41 50 c3", "Deity or cult description"),
        Point::keep(DEITY_CONDITIONS, "48 8b c4 48 89 58 10 48 89 68 18 48 89 70 20", "Deity conditions in the country's scope"),
        Point::keep(0xff53a8, "41 8b 96 74 02 00 00", "Deity icon frame").uses(&[DEITY_FRAME]),
        Point::keep(0xff53ef, "49 8d 4e 70", "Deity effects").uses(&[DEITY_MODIFIERS]),
        Point::keep(0xff5f25, "41 8b 55 74", "Cult icon frame").uses(&[CULT_FRAME]),
        Point::keep(0xff5f65, "49 8d 8d b0 00 00 00", "Cult effects").uses(&[CULT_MODIFIERS]),
        Point::keep(0xfda437, "8b 96 78 01 00 00 ff c2", "Orthodox icon frame").uses(&[ICON_INDEX]),
        Point::keep(0xfda7d1, "48 83 c2 18", "Orthodox icon name").uses(&[ICON_NAME]),
        Point::keep(ICON_DATE, "8b 81 98 0f 00 00 89 02 48 8b c2 c3", "Icon commission date"),
        Point::keep(0xff0470, "8b 15 52 de 34 01", "Icon duration in months").uses(&[ICON_MONTHS]),
        ICON_EFFECT.point(),
        ICON_DESCRIPTION.point(),
        DATE.point(),
        Point::keep(0xfe328e, "ff 50 68 89 45 77 49 8b 4e 58 48 8b 01 ff 50 58", "Fervor cost and name").uses(&[FERVOR_COST, FERVOR_NAME]),
        Point::keep(0xfe33a1, "ff 50 78 48 8b 08 4c 8b 51 50", "Fervor modifier description").uses(&[FERVOR_MODIFIERS]),
        Point::keep(FERVOR_EFFECT, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "Fervor effect name and integer cost"),
        Point::keep(0xff14af, "48 8d 15 ca df 34 01", "Fervor limit").uses(&[FERVOR_LIMIT]),
        Point::keep(0xff13ec, "41 b8 ad 00 00 00", "Monthly fervor gain").uses(&[FERVOR_GAIN]),
        FERVOR_SPENDING.point(),
        FERVOR_NUMBER.point(),
        FERVOR_BALANCE.point(),
        FERVOR_SET.point(),
        Point::keep(HELD_SITES, "40 53 48 83 ec 20 48 8b d9 e8 e2 11 00 00 84 c0", "Holy sites of the faith under its control"),
        Point::keep(0xfe9e54, "4c 8b a7 98 05 00 00 4c 2b a7 90 05 00 00 49 c1 fc 02", "Holy sites limit the number of blessing slots")
            .uses(&[Faith::HOLY_SITES]),
    ]
}

fn named(m: &Memory, key: &CStr, field: &CStr, name: &GameText) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, &[(field, name.as_bytes())])?)
}

fn heading(name: &GameText, body: &[u8]) -> GResult<GameText> {
    text([b"\xa7Y".as_slice(), name.as_bytes(), b"\xa7!\n", body].concat())
}

#[derive(Default)]
struct Rows {
    items: Vec<Entry>,
    tips: Vec<Tip>,
    modifiers: Vec<Box<[Entry]>>,
    current_id: Option<u64>,
}
impl Rows {
    fn push(&mut self, frame: i32, choice: Choice, values: impl Into<Box<[GameText]>>, tip: Tip) {
        self.items.push(Entry { id: self.items.len() as u64, frame, choice, values: values.into() });
        self.tips.push(tip);
    }
    fn finish(self, kind: Rite, button: Tip, current: Tip) -> Options {
        Options {
            conversion_modifiers: self.modifiers.into_boxed_slice(),
            row_tips: self.tips.into_boxed_slice(),
            button,
            current,
            current_id: self.current_id,
            ..Options::new(kind, self.items)
        }
    }
}

pub(in crate::domain::internal) fn conversion_modifiers(m: &Memory, player: Tag, faith: Faith, secondary: bool) -> GResult<Box<[Entry]>> {
    use eu4_harmony_core_native::objects::{ModifierType, StructVec};

    let table = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_owned())?;
    let mut rows = Vec::new();
    let tag = player.0 as usize;
    let set = if secondary { faith.secondary_modifiers() } else { faith.country_modifiers() }.addr();
    // Artwork is indexed by the visible slot in this particular religion's set.
    let source = (u64::from(faith.index(m)? as u32) << 1) | u64::from(secondary);
    for index in 0..table.len(m, containers::MOST)? {
        if crate::modifiers::value(m, set, index as i32)? == 0 {
            continue;
        }
        let record = table.get(m, index, containers::MOST)?.ok_or_else(|| "missing religion modifier type".to_owned())?;
        if HIDDEN.target().call(m, [record.addr(), tag])? as u8 != 0 {
            continue;
        }
        let (_, mut caption) = game_string::written(m, |out| MODIFIER_NAME.target().call(m, [record.addr(), out, tag]))?;
        let scale = 1000i32;
        let mut base = 0i32;
        caption.extend(b": ");
        caption
            .extend(game_string::written(m, |out| MODIFIER_VALUE.target().call(m, [set, out, index, &raw const scale as usize, &raw mut base as usize, 0]))?.1);
        let texture = crate::domain::development::texture(m, set, rows.len())?;
        let choice = Choice { title: text(describe(m, set, Tag(RouteOptions::NO_TAG))?)?, ..Choice::default() };
        let id = source * SHOWN_MODIFIERS as u64 + rows.len() as u64;
        rows.push(Entry { id, frame: 1, choice, values: Box::new([text(caption)?, texture]) });
        if rows.len() == SHOWN_MODIFIERS {
            break;
        }
    }
    Ok(rows.into_boxed_slice())
}

fn conversion(m: &Memory, ctx: &Ctx, other: Faith, secondary: bool, rows: &mut Rows) -> GResult<()> {
    let at = other.addr();
    let valid = m.call(m.vslot(at, VALID)?, &[at])? as u8 != 0;
    let name = if valid { text(other.name().read(m)?)? } else { localized(m, "NO_SECONDARY_RELIGION")? };
    let (may, why) = game_string::written(m, |out| CONVERSION.call(m, [ctx.country.addr(), at, out, usize::from(secondary)]))?;
    let allowed = may as u8 != 0;
    let main = if allowed {
        let key = match (secondary, valid) {
            (false, _) => c"CONVERT_TO",
            (true, true) => c"CONVERT_TO_SECONDARY",
            (true, false) => c"CONVERT_TO_NO_SECONDARY",
        };
        named(m, key, c"NAME", &name)?
    } else {
        text(why)?
    };
    let delayed = if secondary {
        let loss = -i64::from(m.i32(m.at(SECONDARY_PRESTIGE))?) / 1000;
        text([localized(m, "LOSE")?.as_bytes(), b": \xa7R", loss.to_string().as_bytes(), b"\xa7! ", localized(m, "prestige")?.as_bytes(), b"\n"].concat())?
    } else {
        let mut scope = conditions::Scope::new(m, ctx.player, 0)?;
        let lines = tooltip::describe(m, at + Faith::CONVERSION_EFFECT, scope.address())?;
        trim(m, lines.as_bytes())?
    };
    let order = allowed.then(|| d::convert_text(m, ctx.player, other, secondary)).transpose()?;
    let set = if secondary { Faith::SECONDARY_MODIFIERS } else { Faith::COUNTRY_MODIFIERS };
    let mut mods = describe(m, at + set, Tag(RouteOptions::NO_TAG))?;
    mods.push(b'\n');
    mods.extend(describe(m, at + Faith::PROVINCE_MODIFIERS, Tag(RouteOptions::NO_TAG))?);
    let tip = Tip::from(heading(&name, &mods)?);
    let display = if valid { other } else { ctx.country.state_religion(m)?.ok_or_else(|| "missing state religion".to_owned())? };
    rows.modifiers.push(conversion_modifiers(m, ctx.player, display, secondary && valid)?);
    let center = if secondary { GameText::empty() } else { text(game_string::written(m, |out| CENTER.target().call(m, [at, ctx.player.0 as usize, out]))?.1)? };
    rows.push(display.icon(m)?, Choice::new(main, delayed, order)?, [name, center], tip);
    Ok(())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Vec<Options>> {
    let mut options = Vec::new();
    let mut rows = Rows::default();
    if let Some(db) = ReligionDatabase::current(m)? {
        for at in containers::pointers(m, db.addr() + ALL, containers::MOST)? {
            let Some(other) = Faith::from_addr(at) else { continue };
            if ALLOWED.call(m, [faith.addr(), at])? as u8 != 0 && AVAILABLE.call(m, [at])? as u8 != 0 {
                conversion(m, ctx, other, false, &mut rows)?;
            }
        }
    }
    let name = text(faith.name().read(m)?)?;
    let delayed = if CAN_CONVERT.call(m, [faith.addr()])? as u8 == 0 {
        named(m, c"NO_CONVERT_POSSIBLE", c"RELIGION", &name)?
    } else if rows.items.is_empty() {
        localized(m, "NO_POTENTIAL_RELIGION")?
    } else {
        GameText::empty()
    };
    options.push(rows.finish(Rite::Convert, Tip::new(localized(m, "CONVERT")?, delayed), Tip::default()));
    if HAS_SECONDARY.call(m, [faith.addr()])? as u8 != 0 {
        let mut rows = Rows::default();
        for other in d::secondary_candidates(m, ctx.country)? {
            conversion(m, ctx, other, true, &mut rows)?;
        }
        let main = text([b"\xa7Y".as_slice(), localized(m, "CONVERT_SECONDARY")?.as_bytes(), b"\xa7!"].concat())?;
        let mut delayed = named(m, c"SECONDARY_RELIGION_DESC", c"NAME", &name)?.as_bytes().to_vec();
        let enabled = POTENTIAL_SECONDARY.call(m, [ctx.country.addr()])? as u8 != 0;
        if !enabled {
            delayed.extend(localized(m, "NO_POTENTIAL_SECONDARY_RELIGION")?.as_bytes());
        }
        let mut secondary = rows.finish(Rite::Secondary, Tip::new(main, text(delayed)?), Tip::default());
        secondary.enabled = enabled;
        options.push(secondary);
    }
    if d::has(m, d::HAS_DEITIES, ctx.country)? {
        options.push(personal(m, ctx, true)?);
    }
    if d::has(m, d::HAS_CULTS, ctx.country)? {
        options.push(personal(m, ctx, false)?);
    }
    if let Some(fervor) = d::fervor(m, ctx.country)? {
        options.push(powers(m, ctx, fervor)?);
    }
    if d::has(m, d::HAS_ICONS, ctx.country)? {
        options.push(icons(m, ctx)?);
    }
    let count = faith.holy_sites().len(m, containers::MOST)?.min(d::religion_aspects(m, ctx.country, d::RELIGION_BLESSINGS)?.len());
    if count > 0 {
        options.push(blessings(m, ctx, faith, count)?);
    }
    Ok(options)
}

fn personal(m: &Memory, ctx: &Ctx, deity: bool) -> GResult<Options> {
    let country = ctx.country;
    let (kind, own, choices, check, button, empty, explanation) = if deity {
        (Rite::Deity, country.personal_deity(m)?, d::deities(m)?, d::MAY_CHANGE_DEITY, "RV_PICK_DEITY", "RV_NO_DEITY_TITLE", "RV_NO_DEITY_DESC")
    } else {
        (Rite::Cult, country.cult(m)?, d::cults(m)?, d::MAY_CHANGE_CULT, "RV_PICK_CULT", "RV_NO_CULT_TITLE", "RV_NO_CULT_DESC")
    };
    let (may, why) = game_string::written(m, |out| check.call(m, [country.addr(), out]))?;
    let button = Tip::new(localized(m, button)?, text(why)?);
    let reminder = localized(m, explanation)?;
    let mut current = Tip::new(localized(m, empty)?, reminder.clone());
    let mut rows = Rows::default();
    for at in choices {
        if deity && own != at && !conditions::holds(m, at + d::DEITY_POTENTIAL, ctx.player, 0)? {
            continue;
        }
        let name = text(game_string::read(m, NAME.call(m, [at])?)?)?;
        let description = text(game_string::read(m, DESCRIPTION.call(m, [at])?)?)?;
        let (tip, choice) = if deity {
            let mut scope = conditions::Scope::new(m, ctx.player, 0)?;
            let (allowed, reasons) = game_string::written(m, |out| DEITY_CONDITIONS.call(m, [at, scope.address(), out]))?;
            let delayed = text(reasons)?;
            let main = heading(&name, description.as_bytes())?;
            if own == at {
                current = Tip::new(main.clone(), reminder.clone());
            }
            let key = game_string::key(m, at + d::DEITY_KEY)?;
            let order = (may as u8 != 0 && own != at && allowed as u8 != 0).then(|| d::deity_text(ctx.player, &key));
            let choice = Choice::new(named(m, c"RV_PICK_DEITY_THIS", c"NAME", &name)?, delayed.clone(), order)?;
            (Tip::new(main, delayed), choice)
        } else {
            if own == at {
                current = Tip::new(name.clone(), text([description.as_bytes(), b"\n-----------------\n", reminder.as_bytes()].concat())?);
            }
            let key = game_string::key(m, at + d::CULT_KEY)?;
            let allowed = may as u8 != 0 && own != at && conditions::holds(m, at + d::CULT_ALLOW, ctx.player, 0)?;
            let choice = Choice::new(named(m, c"RV_PICK_CULT_THIS", c"CULTNAME", &name)?, GameText::empty(), allowed.then(|| d::cult_text(ctx.player, &key)))?;
            (Tip::new(name.clone(), description.clone()), choice)
        };
        if own == at {
            rows.current_id = Some(rows.items.len() as u64);
        }
        let frame = m.i32(at + if deity { DEITY_FRAME } else { CULT_FRAME })?;
        let effect = text(describe(m, at + if deity { DEITY_MODIFIERS } else { CULT_MODIFIERS }, Tag(RouteOptions::NO_TAG))?)?;
        rows.push(frame, choice, [name, effect], tip);
    }
    let mut options = rows.finish(kind, button, current);
    options.enabled = may as u8 != 0;
    Ok(options)
}

fn powers(m: &Memory, ctx: &Ctx, fervor: usize) -> GResult<Options> {
    let active = containers::pointers(m, fervor + d::FERVOR_ACTIVE, containers::MOST)?;
    let mut items = Vec::new();
    for effect in d::fervor_effects(m)? {
        let on = active.contains(&effect);
        if !on && !conditions::holds(m, effect + d::FERVOR_POTENTIAL, ctx.player, 0)? {
            continue;
        }
        let field = |slot| m.call(m.vslot(effect, slot)?, &[effect]);
        let name = field(FERVOR_NAME)?;
        let status = localized(m, if on { "ENABLED" } else { "DISABLED" })?;
        let main = text([game_string::read(m, name)?.as_slice(), b": \xa7Y", status.as_bytes(), b"\xa7!"].concat())?;
        let cost = field(FERVOR_COST)? as i32;
        let (_, mut delayed) =
            game_string::written(m, |out| FERVOR_EFFECT.call(m, [out, c"FERVOR_EFFECT".as_ptr() as usize, 0, name, 0, std::ptr::from_ref(&cost) as usize]))?;
        delayed.push(b'\n');
        delayed.extend(describe(m, field(FERVOR_MODIFIERS)?, Tag(RouteOptions::NO_TAG))?);
        let (may, why) = game_string::written(m, |out| d::MAY_ENABLE_FERVOR.call(m, [fervor, effect, out]))?;
        if may as u8 == 0 {
            crate::economy::ensure_paragraph_break(&mut delayed);
            delayed.extend(why);
        }
        let key = game_string::key(m, effect + d::FERVOR_KEY)?;
        let choice = Choice::new(main, text(delayed)?, (on || may as u8 != 0).then(|| d::fervor_text(ctx.player, &key)))?;
        items.push(Entry { id: items.len() as u64, frame: 1 + i32::from(on), choice, values: Box::new([localized(m, &format!("{key}_short"))?]) });
    }
    let mut powers = Options::new(Rite::Fervor, items);
    powers.fervor = Some(Box::new(fervor_values(m, ctx, fervor)?));
    Ok(powers)
}

fn fervor_values(m: &Memory, ctx: &Ctx, fervor: usize) -> GResult<FervorValues> {
    use crate::economy::{
        self,
        Value::{Fixed, Text},
    };
    use eu4_harmony_core_native::objects::campaign::functions::COUNTRY_NAME;

    let country = ctx.country.addr();
    let who = game_string::read(m, COUNTRY_NAME.call(m, [&raw const ctx.player.0 as usize, 0, 0, 0])?)?;
    let values = crate::modifiers::values(m, country)?;
    let scale = 1000i32;
    let (_, mut sources) =
        game_string::written(m, |out| economy::FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, FERVOR_GAIN, &raw const scale as usize, 0, 0]))?;
    let mut spent = 0i32;
    let (_, costs) = game_string::written(m, |out| FERVOR_SPENDING.target().call(m, [fervor, &raw mut spent as usize, out]))?;
    sources.extend(costs);
    let net = crate::modifiers::value(m, values, FERVOR_GAIN as i32)?.wrapping_sub(spent);
    let change = text(game_string::written(m, |out| FERVOR_BALANCE.target().call(m, [out, &raw const net as usize, 2, 1, 0]))?.1)?;
    let decimal = |value: i32| text(game_string::written(m, |out| FERVOR_NUMBER.target().call(m, [out, &raw const value as usize, 2, 0]))?.1);
    let limit = decimal(m.i32(m.at(FERVOR_LIMIT))?)?;
    let raw = m.i32(fervor + d::FERVOR_VALUE)?;
    let value = decimal(raw)?;
    let gain = economy::localized(m, c"FERVOR_INCREASE_DESC", [(c"WHO", Text(&who)), (c"VAL", Text(change.as_bytes())), (c"MAX", Text(limit.as_bytes()))])?;
    let current = economy::localized(m, c"CURRENT_FERVOR", [(c"WHO", Text(&who)), (c"VAL", Fixed(raw)), (c"MAX", Text(limit.as_bytes()))])?;
    let effect = describe(m, FERVOR_SET.target().call(m, [country])?, Tag(RouteOptions::NO_TAG))?;
    let delayed =
        if effect.is_empty() { GameText::empty() } else { text([b"\n".as_slice(), localized(m, "FERVOR_VALUE_EFFECT")?.as_bytes(), b"\n", &effect].concat())? };
    Ok(FervorValues { change, value, change_tip: Tip::new(gain, text(sources)?), value_tip: Tip::new(current, delayed) })
}

fn icons(m: &Memory, ctx: &Ctx) -> GResult<Options> {
    let own = ctx.country.icon(m)?;
    let mut current = Tip::from(localized(m, "NO_ICON_COMMISSIONED")?);
    let mut rows = Rows::default();
    for (place, at) in d::religion_list(m, ctx.country, d::RELIGION_ICONS)?.into_iter().enumerate() {
        let (may, why) = game_string::written(m, |out| d::MAY_COMMISSION_ICON.call(m, [ctx.country.addr(), at, out]))?;
        let choice = Choice::new(text(why)?, GameText::empty(), (may as u8 != 0).then(|| d::icon_text(ctx.player, place)))?;
        let name = text(game_string::read(m, at + ICON_NAME)?)?;
        let (_, lines) = game_string::written(m, |out| ICON_DESCRIPTION.target().call(m, [at, out, ctx.player.0 as usize, 0]))?;
        let tip = Tip::from(heading(&name, &lines)?);
        let (_, mut effects) = game_string::written(m, |out| ICON_EFFECT.target().call(m, [at, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?;
        let label = text(effects.clone())?;
        if own == at {
            rows.current_id = Some(rows.items.len() as u64);
            let mut date = 0i32;
            let address = std::ptr::from_mut(&mut date) as usize;
            ICON_DATE.call(m, [ctx.country.addr(), address])?;
            ADD_MONTHS.call(m, [address, m.i32(m.at(ICON_MONTHS))? as usize])?;
            let (_, until) = game_string::written(m, |out| DATE.target().call(m, [address, out, 0]))?;
            effects.push(b'\n');
            effects.extend(named(m, c"LASTS_ICON_UNTIL", c"WHEN", &text(until)?)?.as_bytes());
            current = Tip::new(heading(&name, &effects)?, text(lines)?);
        }
        rows.push(m.i32(at + ICON_INDEX)?.saturating_add(1), choice, [heading(&name, &[])?, label], tip);
    }
    Ok(rows.finish(Rite::Icon, Tip::from(localized(m, "SELECT_ICON_TO_BECOMMISSIONED")?), current))
}

fn blessings(m: &Memory, ctx: &Ctx, faith: Faith, count: usize) -> GResult<Options> {
    let chosen = ctx.country.blessings().read(m, containers::MOST)?;
    let held = HELD_SITES.call(m, [faith.addr()])? as i32;
    let mut items = Vec::with_capacity(count);
    for slot in 0..count {
        let (title, detail, texture) = if let Some(&aspect) = chosen.get(slot) {
            let key = game_string::text_address(m, aspect.name().addr())?;
            let title = text(game_string::localized(m, key)?)?;
            let (_, effect) =
                game_string::written(m, |out| aspects::ASPECT_EFFECT.call(m, [aspect.addr(), out, ctx.player.0 as usize, RouteOptions::NO_TAG as usize]))?;
            (title, text(effect)?, aspects::texture(m, aspect)?)
        } else {
            (localized(m, "BLESSINGS_EXPLAIN")?, GameText::empty(), GameText::empty())
        };
        let choice = Choice::new(title, detail, None)?;
        items.push(Entry { id: slot as u64, frame: 1 + i32::from(slot as i32 >= held), choice, values: Box::new([texture]) });
    }
    let mut result = Options::new(Rite::Blessing, items);
    result.holy_sites = holy_sites(m, ctx, faith)?;
    Ok(result)
}

fn holy_sites(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Box<[HolySite]>> {
    let provinces = crate::province_array(m, ctx.world)?;
    let religion = faith.name().read(m)?;
    let explanation = localized(m, "BLESSINGS_EXPLAIN")?;
    let mut sites = Vec::new();
    for id in faith.holy_sites().read(m, containers::MOST)? {
        let Some(province) = provinces.get(id as usize) else { continue };
        let name = province_name(m, province)?;
        let owner = province.owner(m)?;
        let controlled = owner.valid()
            && owner.index() >= 0
            && match ctx.countries.get(m, owner.index() as usize)? {
                Some(country) => country.state_religion(m)? == Some(faith),
                None => false,
            };
        let converted = province.religion(m)? == Some(faith);
        let mut lines = Vec::new();
        for (condition, key) in [(controlled, c"MUST_BE_CONTROLLED_BY_RELIGION"), (converted, c"MUST_BE_RELIGION")] {
            if !lines.is_empty() {
                lines.push(b'\n');
            }
            lines.extend(if condition { b"\xa7G" } else { b"\xa7R" });
            lines.extend(game_string::localized_with(m, key.as_ptr() as usize, &[(c"NAME", name.as_bytes()), (c"RELIGION", &religion)])?);
            lines.extend(b"\xa7!");
        }
        sites.push(HolySite { name, tip: Tip::new(text(lines)?, explanation.clone()), held: controlled && converted });
    }
    Ok(sites.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn heading_keeps_game_bytes() {
        let name = text(vec![0xe9]).unwrap();
        assert_eq!(heading(&name, b"\xa3").unwrap().as_bytes(), b"\xa7Y\xe9\xa7!\n\xa3");
    }

    #[test]
    fn options_count_row_and_control_text() {
        let mut rows = Rows::default();
        rows.push(1, Choice::default(), [number(2).unwrap()], Tip::new(number(33).unwrap(), number(444).unwrap()));
        let options = rows.finish(Rite::Deity, Tip::from(number(5).unwrap()), Tip::from(number(6).unwrap()));
        assert_eq!(options.bytes(), size_of::<Entry>() + size_of::<GameText>() + size_of::<Tip>() + 8);
    }

    #[test]
    fn conversion_counts_nested_rows_and_texture_paths() {
        let mut rows = Rows::default();
        let choice = Choice { title: number(111).unwrap(), ..Choice::default() };
        rows.modifiers.push(Box::new([Entry { id: 1, frame: 1, choice, values: Box::new([number(22).unwrap(), number(3).unwrap()]) }]));
        let options = rows.finish(Rite::Convert, Tip::default(), Tip::default());
        assert_eq!(options.bytes(), size_of::<Box<[Entry]>>() + size_of::<Entry>() + 2 * size_of::<GameText>() + 6);
    }
}
