//! Faith controls whose captions, row descriptions and actions differ.
use super::*;
use crate::domain::{dialogs::hover::topbar::describe, internal::tooltip::trim, CheckedCall};
use eu4_harmony_core_native::objects::{gui::functions::ADD_MONTHS, list, RouteOptions};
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
const DEITY_PICK_EFFECT: usize = 0x1c8;
const DEITY_REMOVE_EFFECT: usize = 0x200;
const CULT_FRAME: usize = 0x74;
const CULT_MODIFIERS: usize = 0xb0;
const CULT_PICK_EFFECT: usize = 0x278;
const CULT_REMOVE_EFFECT: usize = 0x2b0;
const EFFECT_VEC: usize = 0x10;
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
static SCHOOL_EFFECT: CheckedCall<4> = CheckedCall::direct(0xfdad56, "e8 e5 12 dd ff", "Religious school modifier or invite effect");
static INVITE_CONDITIONS: CheckedCall<3> = CheckedCall::direct(0xfdb360, "e8 eb 04 dd ff", "Scholar invitation conditions");
static FIND_SCHOOL_RELATION: CheckedCall<3> = CheckedCall::direct(0xfdadf4, "e8 67 4f dd ff", "Find relation between two religious schools");
static SCHOOL_RELATION_KEY: CheckedCall<1> = CheckedCall::direct(0xfdae07, "e8 34 25 dd ff", "Localisation key for a school relation");
const GROUP_INDEX: usize = 0x58;
const GROUP_RELATIONS: usize = 0x18;
const RELATIONS_DATA: usize = 0x20;
const RELATION_KIND: usize = 0x28;
static DAY_OF_MONTH: CheckedCall<1> = CheckedCall::direct(0xe3c92f, "e8 ec b7 68 00", "Zero-based day of the month");
static DAY_OF_YEAR: CheckedCall<1> = CheckedCall::direct(0xe3c943, "e8 c8 34 29 ff", "Day of the year");
static MONTH_AND_YEAR: CheckedCall<2> = CheckedCall::direct(0xe3f130, "e8 cb 6f 8a ff", "Format a date as month and year");
static COLORED_PERCENT: CheckedCall<4> = CheckedCall::direct(0xe3d4d3, "e8 48 f1 67 00", "Format a colored percentage");
const MONTH_DAYS: usize = 0x1c3a5c8;
const HARMONIZATION_SPEED: i32 = 0x12a;
const YEARLY_HARMONIZATION: usize = 0x233e298;
const HARMONIZATION_YEAR_HOURS: i32 = 0x2238;
const MIN_HARMONIZE_DEVELOPMENT: usize = 0x233dcb0;
const HARMONY_LOSS_ON_START: usize = 0x233dca4;
const RELIGION_DEVELOPMENT: usize = 0x20d8;
const CANDIDATE_GROUP: usize = 0x8;
const CANDIDATE_UNITY: usize = 0x10;
const FORMAT_PROV_VEC: GameFunction<2> = GameFunction::at(0x423280);
const MISSIONARY_QUEUE_KIND: usize = 0x70;
const MISSIONARY_PROVINCE: usize = 0x38;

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
        Point::keep(0xfdd738, "48 81 c1 c8 01 00 00", "Deity picked effect").uses(&[DEITY_PICK_EFFECT]),
        Point::keep(0xfdd855, "48 81 c1 00 02 00 00", "Deity removed effect").uses(&[DEITY_REMOVE_EFFECT]),
        Point::keep(0xff5f25, "41 8b 55 74", "Cult icon frame").uses(&[CULT_FRAME]),
        Point::keep(0xff5f65, "49 8d 8d b0 00 00 00", "Cult effects").uses(&[CULT_MODIFIERS]),
        Point::keep(0xfde2d7, "48 81 c1 78 02 00 00", "Cult picked effect").uses(&[CULT_PICK_EFFECT]),
        Point::keep(0xfde05a, "48 81 c1 b0 02 00 00", "Cult removed effect").uses(&[CULT_REMOVE_EFFECT]),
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
        SCHOOL_EFFECT.point(),
        INVITE_CONDITIONS.point(),
        FIND_SCHOOL_RELATION.point(),
        SCHOOL_RELATION_KEY.point(),
        Point::keep(0xfdade4, "48 63 48 58", "Religion group one-based index").uses(&[GROUP_INDEX]),
        Point::keep(0xfdade8, "49 8b 41 18 48 8b 7c c8 f8", "School relation tables by religion group").uses(&[GROUP_RELATIONS]),
        Point::keep(0xfdadfc, "48 8b 47 20 48 8b 0c c8 8b 49 28", "School relation entry and attitude").uses(&[RELATIONS_DATA, RELATION_KIND]),
        DAY_OF_MONTH.point(),
        DAY_OF_YEAR.point(),
        MONTH_AND_YEAR.point(),
        COLORED_PERCENT.point(),
        Point::keep(0xe3c94d, "48 8d 0d 74 dc df 00", "Days per month table").uses(&[MONTH_DAYS]),
        Point::keep(0xe3c9e0, "81 38 2a 01 00 00", "Harmonization speed modifier").uses(&[HARMONIZATION_SPEED as usize]),
        Point::keep(0xe3ca2a, "48 63 15 67 18 50 01", "Base yearly harmonization progress").uses(&[YEARLY_HARMONIZATION]),
        Point::keep(0xe3cacf, "69 c2 38 22 00 00", "Hours per year for harmonization completion").uses(&[HARMONIZATION_YEAR_HOURS as usize]),
        Point::keep(
            0xe3da55,
            "69 05 51 02 50 01 e8 03 00 00 49 8b 89 d8 20 00 00",
            "Minimum development and country development by religion for harmonization",
        )
        .uses(&[MIN_HARMONIZE_DEVELOPMENT, RELIGION_DEVELOPMENT]),
        Point::keep(0xe3da90, "48 8b 10 48 8b 40 10", "Religions in a group for harmonization development").uses(&[list::ITEM, list::NEXT]),
        Point::keep(0xe40823, "4d 8b 26 4d 8b 6e 08 41 8b 46 10", "Harmonization candidate religion, group and unity gain")
            .uses(&[CANDIDATE_GROUP, CANDIDATE_UNITY]),
        Point::keep(0xe40bba, "4c 8d 86 40 10 00 00", "Active harmonization entry on the country").uses(&[crate::Country::HARMONIZING]),
        Point::keep(0xe3e091, "44 8b 05 0c fc 4f 01", "Harmony lost when starting harmonization").uses(&[HARMONY_LOSS_ON_START]),
        Point::keep(FORMAT_PROV_VEC, "48 89 5c 24 20 48 89 4c 24 08 55 56 57 41 54 41", "Format canceled missionary province vector"),
        Point::keep(0xe3dbcf, "ff 50 70 3c 05 0f 85 9d 00 00 00 48 8b 53 38", "Missionary construction kind and province on harmonization")
            .uses(&[MISSIONARY_QUEUE_KIND, MISSIONARY_PROVINCE]),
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
    icon_tips: Vec<Tip>,
    modifiers: Vec<Box<[Entry]>>,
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
            icon_tips: self.icon_tips.into_boxed_slice(),
            button,
            current,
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
        text([localized(m, "LOSE")?.as_bytes(), b": \xa7R", loss.to_string().as_bytes(), b"\xa7! ", localized(m, "prestige")?.as_bytes()].concat())?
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
    let mut icon_main = heading(&name, &mods)?.into_bytes();
    while icon_main.last() == Some(&b'\n') {
        icon_main.pop();
    }
    let tip = Tip::from(text(icon_main)?);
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
    let convert_title = localized(m, "CONVERT")?;
    let mut convert = rows.finish(Rite::Convert, Tip::new(convert_title.clone(), delayed), Tip::default());
    convert.title = convert_title;
    options.push(convert);
    if HAS_SECONDARY.call(m, [faith.addr()])? as u8 != 0 {
        let mut rows = Rows::default();
        for other in d::secondary_candidates(m, ctx.country)? {
            conversion(m, ctx, other, true, &mut rows)?;
        }
        let secondary_title = localized(m, "CONVERT_SECONDARY")?;
        let main = text([b"\xa7Y".as_slice(), secondary_title.as_bytes(), b"\xa7!"].concat())?;
        let mut delayed = named(m, c"SECONDARY_RELIGION_DESC", c"NAME", &name)?.as_bytes().to_vec();
        let enabled = POTENTIAL_SECONDARY.call(m, [ctx.country.addr()])? as u8 != 0;
        if !enabled {
            delayed.extend(localized(m, "NO_POTENTIAL_SECONDARY_RELIGION")?.as_bytes());
        }
        let mut secondary = rows.finish(Rite::Secondary, Tip::new(main, text(delayed)?), Tip::default());
        secondary.title = secondary_title;
        secondary.enabled = enabled;
        options.push(secondary);
    }
    if d::has(m, d::HAS_DEITIES, ctx.country)? {
        options.push(personal(m, ctx, faith, true)?);
    }
    if d::has(m, d::HAS_CULTS, ctx.country)? {
        options.push(personal(m, ctx, faith, false)?);
    }
    if let Some(fervor) = d::fervor(m, ctx.country)? {
        options.push(powers(m, ctx, fervor)?);
    }
    if d::has(m, d::HAS_ICONS, ctx.country)? {
        options.push(icons(m, ctx)?);
    }
    if let Some(scholar) = scholars(m, ctx)? {
        options.push(scholar);
    }
    if let Some(harmony) = harmonization(m, ctx, faith)? {
        options.push(harmony);
    }
    let count = faith.holy_sites().len(m, containers::MOST)?.min(d::religion_aspects(m, ctx.country, d::RELIGION_BLESSINGS)?.len());
    if count > 0 {
        options.push(blessings(m, ctx, faith, count)?);
    }
    Ok(options)
}

fn personal(m: &Memory, ctx: &Ctx, faith: Faith, deity: bool) -> GResult<Options> {
    let country = ctx.country;
    let (kind, own, choices, check, pick_key, empty_name, empty, explanation) = if deity {
        (Rite::Deity, country.personal_deity(m)?, d::deities(m)?, d::MAY_CHANGE_DEITY, "RV_PICK_DEITY", "RV_NO_DEITY", "RV_NO_DEITY_TITLE", "RV_NO_DEITY_DESC")
    } else {
        (Rite::Cult, country.cult(m)?, d::cults(m)?, d::MAY_CHANGE_CULT, "RV_PICK_CULT", "RV_NO_CULT", "RV_NO_CULT_TITLE", "RV_NO_CULT_DESC")
    };
    let (may, why) = game_string::written(m, |out| check.call(m, [country.addr(), out]))?;
    let button = Tip::new(localized(m, pick_key)?, text(why)?);
    let reminder = localized(m, explanation)?;
    let mut current = Tip::new(localized(m, empty)?, reminder.clone());
    let mut current_name = localized(m, empty_name)?;
    let mut current_effect = GameText::empty();
    let mut current_frame = None;
    let mut rows = Rows::default();
    for at in choices {
        if deity && own != at && !conditions::holds(m, at + d::DEITY_POTENTIAL, ctx.player, 0)? {
            continue;
        }
        let name = text(game_string::read(m, NAME.call(m, [at])?)?)?;
        let description = text(game_string::read(m, DESCRIPTION.call(m, [at])?)?)?;
        let frame = m.i32(at + if deity { DEITY_FRAME } else { CULT_FRAME })?;
        let effect = text(describe(m, at + if deity { DEITY_MODIFIERS } else { CULT_MODIFIERS }, Tag(RouteOptions::NO_TAG))?)?;
        if own == at {
            current_name = name.clone();
            current_effect = effect.clone();
            current_frame = Some(frame);
        }
        let (tip, choice) = if deity {
            let mut scope = conditions::Scope::new(m, ctx.player, 0)?;
            let (allowed, reasons) = game_string::written(m, |out| DEITY_CONDITIONS.call(m, [at, scope.address(), out]))?;
            let delayed = text(reasons)?;
            let main = heading(&name, description.as_bytes())?;
            if own == at {
                current = Tip::new(main.clone(), reminder.clone());
            }
            let key = game_string::key(m, at + d::DEITY_KEY)?;
            let enabled = may as u8 != 0 && own != at && allowed as u8 != 0;
            let order = enabled.then(|| d::deity_text(ctx.player, &key));
            let mut choice = Choice::new(button.main.clone(), button.delayed.clone(), order)?;
            if enabled {
                let mut body = named(m, c"CONFIRM_NEW_DEITY_DESC", c"NAME", &name)?.into_bytes();
                if !body.ends_with(b"\n") {
                    body.push(b'\n');
                }
                body.extend_from_slice(effect.as_bytes());
                for (target, offset, header) in [(at, DEITY_PICK_EFFECT, "NEW_DEITY_EFFECT"), (own, DEITY_REMOVE_EFFECT, "DEITY_REMOVED_EFFECT")] {
                    if target != 0
                        && containers::span(
                            m.ptr(target + offset + EFFECT_VEC)?,
                            m.ptr(target + offset + EFFECT_VEC + 8)?,
                            size_of::<usize>(),
                            containers::MOST,
                        )? != 0
                    {
                        crate::economy::ensure_paragraph_break(&mut body);
                        body.extend_from_slice(localized(m, header)?.as_bytes());
                        body.push(b'\n');
                        body.extend_from_slice(tooltip::effect_lines(m, target + offset, scope.address())?.as_bytes());
                    }
                }
                choice = choice.confirmed(localized(m, "CONFIRM_NEW_DEITY_TITLE")?, text(body)?);
            }
            (Tip::new(main, delayed), choice)
        } else {
            if own == at {
                current = Tip::new(name.clone(), text([description.as_bytes(), b"\n-----------------\n", reminder.as_bytes()].concat())?);
            }
            if !conditions::holds(m, at + d::CULT_ALLOW, ctx.player, 0)? {
                continue;
            }
            let key = game_string::key(m, at + d::CULT_KEY)?;
            let allowed = may as u8 != 0 && own != at;
            let mut choice = Choice::new(button.main.clone(), button.delayed.clone(), allowed.then(|| d::cult_text(ctx.player, &key)))?;
            if allowed {
                let mut scope = conditions::Scope::new(m, ctx.player, 0)?;
                let mut body = named(m, c"CONFIRM_NEW_CULT_DESC", c"NAME", &name)?.into_bytes();
                if !body.ends_with(b"\n") {
                    body.push(b'\n');
                }
                body.extend_from_slice(effect.as_bytes());
                for (target, offset, wrap_key) in [(own, CULT_REMOVE_EFFECT, c"CULT_REMOVED_EFFECT"), (at, CULT_PICK_EFFECT, c"CULT_PICKED_EFFECT")] {
                    if target != 0
                        && containers::span(
                            m.ptr(target + offset + EFFECT_VEC)?,
                            m.ptr(target + offset + EFFECT_VEC + 8)?,
                            size_of::<usize>(),
                            containers::MOST,
                        )? != 0
                    {
                        let fx = tooltip::effect_lines(m, target + offset, scope.address())?;
                        crate::economy::ensure_paragraph_break(&mut body);
                        body.extend_from_slice(named(m, wrap_key, c"EFFECT", &fx)?.as_bytes());
                    }
                }
                choice = choice.confirmed(localized(m, "CONFIRM_NEW_CULT_TITLE")?, text(body)?);
            }
            (Tip::new(name.clone(), description.clone()), choice)
        };
        rows.push(frame, choice, [name, effect], tip);
    }
    if !deity {
        let religion = faith.name().read(m)?;
        let help = crate::economy::localized(m, c"CULT_HELP_DESC", [(c"RELIGION", crate::economy::Value::Text(&religion))])?;
        rows.items.push(Entry { id: u64::MAX, frame: -1, choice: Choice::default(), values: Box::new([help]) });
    }
    let mut options = rows.finish(kind, button, current);
    options.current_name = current_name;
    options.current_effect = current_effect;
    options.current_frame = current_frame;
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
        let choice = Choice::new(main, trim(m, &delayed)?, (on || may as u8 != 0).then(|| d::fervor_text(ctx.player, &key)))?;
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
    let delayed = if effect.is_empty() { GameText::empty() } else { trim(m, &[localized(m, "FERVOR_VALUE_EFFECT")?.as_bytes(), b"\n", &effect].concat())? };
    Ok(FervorValues {
        change,
        value,
        change_tip: Tip::new(trim(m, gain.as_bytes())?, trim(m, &sources)?),
        value_tip: Tip::new(trim(m, current.as_bytes())?, delayed),
    })
}

fn icons(m: &Memory, ctx: &Ctx) -> GResult<Options> {
    let own = ctx.country.icon(m)?;
    let mut current = Tip::from(localized(m, "NO_ICON_COMMISSIONED")?);
    let mut current_frame = None;
    let mut rows = Rows::default();
    for (place, at) in d::religion_list(m, ctx.country, d::RELIGION_ICONS)?.into_iter().enumerate() {
        let (may, why) = game_string::written(m, |out| d::MAY_COMMISSION_ICON.call(m, [ctx.country.addr(), at, out]))?;
        let enabled = may as u8 != 0;
        let mut choice = Choice::new(text(why.clone())?, GameText::empty(), enabled.then(|| d::icon_text(ctx.player, place)))?;
        if enabled {
            let body = crate::economy::localized(m, c"CONFIRMICON_TEXT", [(c"EFFECT", crate::economy::Value::Text(&why))])?;
            choice = choice.confirmed(localized(m, "CONFIRMICON")?, body);
        }
        let name = text(game_string::read(m, at + ICON_NAME)?)?;
        let (_, lines) = game_string::written(m, |out| ICON_DESCRIPTION.target().call(m, [at, out, ctx.player.0 as usize, 0]))?;
        let tip = Tip::from(heading(&name, &lines)?);
        let (_, mut effects) = game_string::written(m, |out| ICON_EFFECT.target().call(m, [at, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?;
        let label = text(effects.clone())?;
        let frame = m.i32(at + ICON_INDEX)?.saturating_add(1);
        if own == at {
            current_frame = Some(frame);
            let mut date = 0i32;
            let address = std::ptr::from_mut(&mut date) as usize;
            ICON_DATE.call(m, [ctx.country.addr(), address])?;
            ADD_MONTHS.call(m, [address, m.i32(m.at(ICON_MONTHS))? as usize])?;
            let (_, until) = game_string::written(m, |out| DATE.target().call(m, [address, out, 0]))?;
            effects.push(b'\n');
            effects.extend(named(m, c"LASTS_ICON_UNTIL", c"WHEN", &text(until)?)?.as_bytes());
            current = Tip::new(heading(&name, &effects)?, text(lines)?);
        }
        rows.push(frame, choice, [heading(&name, &[])?, label], tip);
    }
    let mut options = rows.finish(Rite::Icon, Tip::from(localized(m, "SELECT_ICON_TO_BECOMMISSIONED")?), current);
    options.current_frame = current_frame;
    Ok(options)
}

fn scholars(m: &Memory, ctx: &Ctx) -> GResult<Option<Options>> {
    use crate::economy::{localized as fill, Value::Text};

    let schools = d::schools(m, ctx.country)?;
    if schools.is_empty() || !forts::drilling(m)? {
        return Ok(None);
    }
    let own = ctx.country.school(m)?;
    let has_own = own != 0 && m.call(m.vslot(own, faith_stats::SCHOOL_PRESENT)?, &[own])? as u8 != 0;
    let current_name = if own != 0 {
        let key = game_string::key(m, m.call(m.vslot(own, faith_stats::SCHOOL_NAME)?, &[own])?)?;
        if key.is_empty() {
            GameText::empty()
        } else {
            localized(m, &key)?
        }
    } else {
        GameText::empty()
    };
    let current = faith_stats::school(m, ctx.country)?;
    let button = Tip::new(localized(m, "INVITE_SCHOLAR_INSTANT_TOOLTIP")?, localized(m, "INVITE_SCHOLAR_DELAYED_TOOLTIP")?);
    let states = ctx.world.religion_states(m)?.map_or(0, |s| s.addr());
    let mut rows = Rows::default();
    for at in schools {
        if d::MAY_INVITE.call(m, [at, ctx.player.0 as usize, 1])? as u8 == 0 {
            continue;
        }
        let name_key = game_string::key(m, m.call(m.vslot(at, faith_stats::SCHOOL_NAME)?, &[at])?)?;
        let name = localized(m, &name_key)?;
        let effect = text(game_string::written(m, |out| SCHOOL_EFFECT.target().call(m, [at, out, ctx.player.0 as usize, 0]))?.1)?;
        let sprite = text(game_string::read(m, at + faith_stats::MODIFIER_SPRITE)?)?;
        let relation = if has_own {
            let group = m.ptr(at + d::SCHOOL_GROUP)?;
            let index = if group != 0 { m.i32(group + GROUP_INDEX)? } else { 0 };
            let table = if states != 0 && index > 0 {
                let tables = m.ptr(states + GROUP_RELATIONS)?;
                if tables != 0 {
                    m.ptr(tables + (index as usize - 1) * 8)?
                } else {
                    0
                }
            } else {
                0
            };
            let found = if table != 0 { FIND_SCHOOL_RELATION.target().call(m, [table, at, own])? as i32 } else { -1 };
            if found >= 0 {
                let entry = m.ptr(m.ptr(table + RELATIONS_DATA)? + found as usize * 8)?;
                let kind = m.u32(entry + RELATION_KIND)? as usize;
                let key = game_string::key(m, SCHOOL_RELATION_KEY.target().call(m, [kind])?)?;
                localized(m, &key)?
            } else {
                GameText::empty()
            }
        } else {
            GameText::empty()
        };
        let school_key = game_string::key(m, at + d::SCHOOL_KEY)?;
        let desc = localized(m, &format!("{school_key}_desc"))?;
        let icon_main = fill(m, c"RELIGIOUS_SCHOOL_ITEM_ICON_INSTANT", [(c"NAME", Text(name.as_bytes())), (c"DESC", Text(desc.as_bytes()))])?;
        let rel_lines = game_string::written(m, |out| faith_stats::SCHOOL_RELATION.target().call(m, [at, out, own]))?.1;
        let icon_delayed = fill(m, c"RELIGIOUS_SCHOOL_ITEM_ICON_DELAYED", [(c"RELATION", Text(&rel_lines))])?;
        rows.icon_tips.push(Tip::new(icon_main, icon_delayed));
        let row_tip = Tip::from(text(game_string::written(m, |out| SCHOOL_EFFECT.target().call(m, [at, out, ctx.player.0 as usize, 1]))?.1)?);
        let allowed = d::MAY_INVITE.call(m, [at, ctx.player.0 as usize, 0])? as u8 != 0;
        let pick_main = text(game_string::written(m, |out| INVITE_CONDITIONS.target().call(m, [at, out, ctx.player.0 as usize]))?.1)?;
        let order = allowed.then(|| d::scholar_text(m, ctx.player, at)).transpose()?;
        let mut choice = Choice::new(pick_main, GameText::empty(), order)?;
        if allowed {
            let title = named(m, c"CONFIRMSCHOLAR", c"SCHOOL", &name)?;
            let body = fill(m, c"CONFIRMSCHOLAR_TEXT", [(c"SCHOOL", Text(name.as_bytes())), (c"EFFECT", Text(row_tip.main.as_bytes()))])?;
            choice = choice.confirmed(title, body);
        }
        rows.push(-1, choice, [name, effect, relation, sprite], row_tip);
    }
    let mut options = rows.finish(Rite::Scholar, button, current);
    options.current_name = current_name;
    Ok(Some(options))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HarmonyCandidate {
    religion: Option<Faith>,
    group: usize,
    unity: i32,
    raw_name: Vec<u8>,
    is_current: bool,
}

fn sort_harmony_candidates(candidates: &mut [HarmonyCandidate]) {
    candidates.sort_by(|a, b| b.unity.cmp(&a.unity).then_with(|| a.raw_name.as_slice().cmp(b.raw_name.as_slice())));
}

fn harmonization_years_left(base_yearly: i32, speed_modifier: i32, progress: i32) -> i32 {
    let rate = ((i64::from(base_yearly) * i64::from(speed_modifier.wrapping_add(1000))) / 1000) as i32;
    if rate == 0 {
        return 0;
    }
    let remaining = 1000i32.wrapping_sub(progress);
    let milli_years = ((i64::from(remaining) * 1000) / i64::from(rate)) as i32;
    let years = milli_years / 1000;
    if milli_years != years * 1000 && milli_years > 0 {
        years + 1
    } else {
        years
    }
}

fn harmonization_completion_date(m: &Memory, ctx: &Ctx) -> GResult<Vec<u8>> {
    let mut date = ctx.date;
    let day = DAY_OF_MONTH.target().call(m, [&raw const date as usize])? as i32;
    date = date.wrapping_sub(day.wrapping_mul(24));
    let mut doy = (DAY_OF_YEAR.target().call(m, [&raw const date as usize])? as i32).wrapping_sub(31);
    let mut months = 0i32;
    let table = m.at(MONTH_DAYS);
    while doy >= 0 && months < 12 {
        months += 1;
        doy -= m.i32(table + months as usize * 4)?;
    }
    ADD_MONTHS.call(m, [&raw mut date as usize, (-months) as usize])?;
    let values = crate::modifiers::values(m, ctx.country.addr())?;
    let speed = crate::modifiers::value(m, values, HARMONIZATION_SPEED)?;
    let base_yearly = m.i32(m.at(YEARLY_HARMONIZATION))?;
    let progress = ctx.country.harmonization_progress(m)?;
    let years = harmonization_years_left(base_yearly, speed, progress);
    date = date.wrapping_add(years.wrapping_mul(HARMONIZATION_YEAR_HOURS));
    Ok(game_string::written(m, |out| MONTH_AND_YEAR.target().call(m, [&raw const date as usize, out]))?.1)
}

fn harmonization(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Option<Options>> {
    use crate::economy::{localized as fill, Value::Text};

    if !d::has(m, d::HAS_HARMONY, ctx.country)? {
        return Ok(None);
    }
    let country = ctx.country;
    let active_religion = country.harmonizing(m)?;
    let active_group = country.harmonizing_group(m)?;
    let button_main = localized(m, "HARMONIZE_WITH_RELIGION")?;
    let button_delayed = if active_group != 0 || active_religion.is_some() {
        let done = harmonization_completion_date(m, ctx)?;
        let raw_progress = country.harmonization_progress(m)?;
        let progress = game_string::written(m, |out| COLORED_PERCENT.target().call(m, [out, &raw const raw_progress as usize, 0, 1]))?.1;
        if active_group != 0 {
            let group_name = game_string::read(m, active_group + scales::GROUP_NAME)?;
            fill(m, c"HARMONIZE_GROUP_DESC_CURRENT", [(c"GROUP", Text(&group_name)), (c"PROGRESS", Text(&progress)), (c"DONE", Text(&done))])?
        } else if let Some(target) = active_religion {
            let target_name = target.name().read(m)?;
            fill(m, c"HARMONIZE_DESC_CURRENT", [(c"RELIGION", Text(&target_name)), (c"PROGRESS", Text(&progress)), (c"DONE", Text(&done))])?
        } else {
            GameText::empty()
        }
    } else {
        let faith_name = faith.name().read(m)?;
        fill(m, c"HARMONIZE_DESC", [(c"NAME", Text(&faith_name))])?
    };

    let mut list = vec![0u64; 3 + d::MOST_CANDIDATES * d::CANDIDATE / 8];
    let base = list.as_mut_ptr() as usize;
    list[0] = m.at(d::CANDIDATE_LIST) as u64;
    list[1] = (base + 0x18) as u64;
    list[2] = d::MOST_CANDIDATES as u64;
    d::HARMONY_CANDIDATES.call(m, [country.addr(), base, 0, 1])?;
    if list[1] != (base + 0x18) as u64 {
        return Err("the game grew the harmonization candidates' list".to_owned().into());
    }
    let count = ((list[2] >> 32) as usize).min(d::MOST_CANDIDATES);
    let mut candidates = Vec::with_capacity(count + 1);
    for i in 0..count {
        let religion = Faith::from_addr(list[3 + i * 3] as usize);
        let group = list[3 + i * 3 + 1] as usize;
        let unity = list[3 + i * 3 + 2] as i32;
        let raw_name = if let Some(r) = religion {
            r.name().read(m)?
        } else if group != 0 {
            game_string::read(m, group + scales::GROUP_NAME)?
        } else {
            Vec::new()
        };
        candidates.push(HarmonyCandidate { religion, group, unity, raw_name, is_current: false });
    }
    sort_harmony_candidates(&mut candidates);
    if active_religion.is_some() || active_group != 0 {
        let unity = m.i32(country.addr() + crate::Country::HARMONIZING + CANDIDATE_UNITY)?;
        candidates.insert(0, HarmonyCandidate { religion: active_religion, group: active_group, unity, raw_name: Vec::new(), is_current: true });
    }

    let dev_table = m.ptr(country.addr() + RELIGION_DEVELOPMENT)?;
    let min_dev = m.i32(m.at(MIN_HARMONIZE_DEVELOPMENT))?;
    let threshold = min_dev.saturating_mul(1000);
    let min_str = min_dev.to_string();
    let when_harmonized = localized(m, "WHEN_HARMONIZED")?;
    let cancel_caption = localized(m, "CANCEL")?;
    let cancel_tip = localized(m, "CANCEL_HARMONIZATION")?;
    let mut items = Vec::with_capacity(candidates.len());
    let mut tips = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let (display_name, frame, order_faith, dev, not_enough_key, modifier) = if let Some(r) = cand.religion {
            let idx = r.index(m)?;
            let dev = if dev_table != 0 && (0..=containers::MOST as i32).contains(&idx) { m.i32(dev_table + idx as usize * 4)? } else { 0 };
            (text(r.name().read(m)?)?, r.icon(m)?, r, dev, c"HARMONIZE_NOT_ENOUGH_DEVELOPMENT", m.ptr(r.addr() + scales::HARMONIZED_MODIFIER)?)
        } else if cand.group != 0 {
            let first = scales::first_faith(m, cand.group)?;
            let group_name = game_string::read(m, cand.group + scales::GROUP_NAME)?;
            let mut dev = 0i32;
            if dev_table != 0 {
                for item in containers::items(m, cand.group, containers::MOST)? {
                    if let Some(r) = Faith::from_addr(item) {
                        let idx = r.index(m)?;
                        if (0..=containers::MOST as i32).contains(&idx) {
                            dev = dev.wrapping_add(m.i32(dev_table + idx as usize * 4)?);
                        }
                    }
                }
            }
            (
                fill(m, c"RELIGIOUS_GROUP", [(c"NAME", Text(&group_name))])?,
                first.icon(m)?,
                first,
                dev,
                c"HARMONIZE_GROUP_NOT_ENOUGH_DEVELOPMENT",
                m.ptr(cand.group + scales::HARMONIZED_GROUP_MODIFIER)?,
            )
        } else {
            continue;
        };
        let allowed = dev >= threshold;
        let mut main_bytes = [b"\xa7Y".as_slice(), display_name.as_bytes(), b"\xa7!"].concat();
        if !allowed {
            let cur_str = (dev / 1000).to_string();
            main_bytes.extend(fill(m, not_enough_key, [(c"MIN", Text(min_str.as_bytes())), (c"CURVAL", Text(cur_str.as_bytes()))])?.into_bytes());
        }
        let delayed = if modifier == 0 {
            GameText::empty()
        } else {
            let unity_val = game_string::written(m, |out| COLORED_PERCENT.target().call(m, [out, &raw const cand.unity as usize, 1, 1]))?.1;
            let unity_line = fill(m, c"UNITY_INCREASE", [(c"VAL", Text(&unity_val))])?;
            let effects = describe(m, modifier, Tag(RouteOptions::NO_TAG))?;
            let mut out = when_harmonized.as_bytes().to_vec();
            out.push(b'\n');
            out.extend(unity_line.into_bytes());
            out.push(b'\n');
            out.extend(effects);
            text(out)?
        };
        let row_tip = Tip::new(text(main_bytes)?, delayed);
        let faith_index = if cand.is_current { -1 } else { order_faith.index(m)? };
        let order = allowed.then(|| d::harmonize_text(ctx.player, faith_index));
        let mut choice = if cand.is_current {
            Choice::new(cancel_tip.clone(), GameText::empty(), order)?
        } else {
            Choice::new(row_tip.main.clone(), row_tip.delayed.clone(), order)?
        };
        if allowed {
            if cand.is_current {
                let raw_progress = country.harmonization_progress(m)?;
                let body = fill(m, c"CANCEL_HARMONIZATION_DESC", [(c"PROGRESS", crate::economy::Value::Fixed(raw_progress))])?;
                choice = choice.confirmed_country_message(cancel_tip.clone(), body);
            } else {
                let mut body = Vec::new();
                if active_group != 0 || active_religion.is_some() {
                    let cur_name = if let Some(r) = active_religion { r.name().read(m)? } else { game_string::read(m, active_group + scales::GROUP_NAME)? };
                    let raw_progress = country.harmonization_progress(m)?;
                    body.extend_from_slice(
                        fill(m, c"SWITCH_HARMONIZATION_DESC", [(c"CURRENT", Text(&cur_name)), (c"PROGRESS", crate::economy::Value::Fixed(raw_progress))])?
                            .as_bytes(),
                    );
                }
                let mut canceled_provs = Vec::<usize>::new();
                for envoy in crate::envoys::all(m, country.addr(), crate::envoys::Kind::Missionary)? {
                    let mission = m.ptr(envoy + crate::domain::foreign::merchants::MISSION)?;
                    if mission == 0 || m.call(m.vslot(mission, MISSIONARY_QUEUE_KIND)?, &[mission])? as u8 != 5 {
                        continue;
                    }
                    let prov_addr = m.ptr(mission + MISSIONARY_PROVINCE)?;
                    let Some(prov) = crate::Province::from_addr(prov_addr) else { continue };
                    let prov_rel = prov.religion(m)?;
                    let matches_cand = (cand.religion.is_some() && prov_rel == cand.religion)
                        || (cand.group != 0 && prov_rel.map(|r| r.group(m)).transpose()? == Some(cand.group));
                    if matches_cand && !canceled_provs.contains(&prov_addr) {
                        canceled_provs.push(prov_addr);
                    }
                }
                if !canceled_provs.is_empty() {
                    let start = canceled_provs.as_ptr() as usize;
                    let end = start + canceled_provs.len() * size_of::<usize>();
                    let vec_hdr = [start, end, end];
                    let (_, provs) = game_string::written(m, |out| FORMAT_PROV_VEC.call(m, [out, vec_hdr.as_ptr() as usize]))?;
                    body.extend_from_slice(fill(m, c"CONFIRM_CANCEL_MISSIONARIES_DESC", [(c"PROVS", Text(&provs))])?.as_bytes());
                }
                let harmony_loss = (-m.i32(m.at(HARMONY_LOSS_ON_START))? / 1000).to_string();
                let done = harmonization_completion_date(m, ctx)?;
                body.extend_from_slice(
                    fill(m, c"CONFIRM_HARMONIZATION_DESC", [(c"HARMONY", Text(harmony_loss.as_bytes())), (c"MONTH_YEAR", Text(&done))])?.as_bytes(),
                );
                let faith_name = faith.name().read(m)?;
                let harmonized_label = if cand.religion.is_some() {
                    [b"\xa7Y".as_slice(), display_name.as_bytes(), b"\xa7!"].concat()
                } else {
                    let group_name = game_string::read(m, cand.group + scales::GROUP_NAME)?;
                    fill(m, c"THE_RELIGIOUS_GROUP", [(c"NAME", Text(&group_name))])?.into_bytes()
                };
                body.push(b'\n');
                body.extend_from_slice(
                    fill(m, c"WHEN_HARMONIZED_LONG", [(c"HARMONIZED", Text(&harmonized_label)), (c"RELIGION", Text(&faith_name))])?.as_bytes(),
                );
                if modifier != 0 {
                    body.push(b'\n');
                    body.extend_from_slice(&describe(m, modifier, Tag(RouteOptions::NO_TAG))?);
                }
                choice = choice.confirmed_country_message(localized(m, "CONFIRM_HARMONIZATION")?, text(body)?);
            }
        }
        let caption = if cand.is_current { cancel_caption.clone() } else { GameText::empty() };
        let id = (u64::from(cand.is_current) << 32) | items.len() as u64;
        items.push(Entry { id, frame, choice, values: Box::new([display_name, caption]) });
        tips.push(row_tip);
    }
    Ok(Some(Options { row_tips: tips.into_boxed_slice(), button: Tip::new(button_main, button_delayed), ..Options::new(Rite::Harmonize, items) }))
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
            (title, trim(m, &effect)?, aspects::texture(m, aspect)?)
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
        let destination =
            if !ctx.player.normal() || crate::domain::discovered(m, province, ctx.player)? { crate::domain::ProvinceId::new(id as u32) } else { None };
        sites.push(HolySite { destination, name, tip: Tip::new(text(lines)?, explanation.clone()), held: controlled && converted });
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
        rows.icon_tips.push(Tip::new(number(77).unwrap(), number(8).unwrap()));
        rows.push(1, Choice::default(), [number(2).unwrap()], Tip::new(number(33).unwrap(), number(444).unwrap()));
        let mut options = rows.finish(Rite::Deity, Tip::from(number(5).unwrap()), Tip::from(number(6).unwrap()));
        options.title = number(99).unwrap();
        options.current_name = number(10).unwrap();
        options.current_effect = number(1).unwrap();
        assert_eq!(options.bytes(), size_of::<Entry>() + size_of::<GameText>() + 2 * size_of::<Tip>() + 16);
    }

    #[test]
    fn harmonization_rounds_fractional_positive_years_up_and_sorts_by_unity_then_name() {
        assert_eq!(harmonization_years_left(0, 0, 200), 0);
        assert_eq!(harmonization_years_left(30, 0, 100), 30);
        assert_eq!(harmonization_years_left(30, 0, 0), 34);
        assert_eq!(harmonization_years_left(30, 250, 0), 28);

        let mut list = vec![
            HarmonyCandidate { religion: None, group: 1, unity: 25, raw_name: b"Vajrayana".to_vec(), is_current: false },
            HarmonyCandidate { religion: None, group: 2, unity: 43, raw_name: b"Pagan".to_vec(), is_current: false },
            HarmonyCandidate { religion: None, group: 3, unity: 25, raw_name: b"Animist".to_vec(), is_current: false },
            HarmonyCandidate { religion: None, group: 4, unity: 23, raw_name: b"Theravada".to_vec(), is_current: false },
        ];
        sort_harmony_candidates(&mut list);
        let groups: Vec<_> = list.iter().map(|c| c.group).collect();
        assert_eq!(groups, [2, 3, 1, 4]);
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
