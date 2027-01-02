use super::{localized, number, province_name, text, trim, Choice, Conversion, Tip};
use crate::domain::internal::ChoiceExt;
use crate::{
    commands::{write, Block},
    domain::{development::modifier_lines, CheckedCall},
    economy::{
        self, GameText,
        Value::{Fixed, Text},
    },
    envoys, Country, Ctx, GResult, Province, Tag,
};
pub use eu4_harmony_core_domain::internal::missionaries::Automatic;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions::COUNTRY_NAME, Province as NativeProvince, Religion},
};
/// Whether the country may send a missionary to the province:
/// `(country, province) -> bool`.
pub const MAY_SEND: GameFunction<2> = GameFunction::at(0x3546b0);
/// Why not, as the province view's tooltip says: `(country, out, province)`,
/// writing nothing when every rule holds.
pub const WHY_NOT: GameFunction<3> = GameFunction::at(0x354a00);
/// The yearly upkeep of a missionary the country sends there, before its
/// multiplier: `(country, out i32*, province) -> out`.
pub const UPKEEP: GameFunction<3> = GameFunction::at(0x34c730);
/// The province's missionary construction, or null: `(province)`.
pub const CONSTRUCTION: GameFunction<1> = GameFunction::at(0xa1a360);
/// The missionary construction's country.
pub const SENDER: usize = 0x80;
/// The country's multiplier of the upkeep, thousandths.
pub const UPKEEP_FACTOR: usize = Country::MISSIONARY_MAINTENANCE;
/// How many of the country's missionaries the game sends by itself.
pub const AUTOMATIC: usize = Country::AUTOMATIC_MISSIONARIES;
pub(in crate::domain) const PROGRESS_SEPARATOR: usize = 0x23266f8;
static DURATION: CheckedCall<5> = CheckedCall::direct(0xfdf6cd, "e8 fe 58 37 ff", "Missionary duration and strength breakdown");
static WEIGHT: CheckedCall<2> = CheckedCall::direct(0xfdf730, "e8 3b 96 a4 ff", "Province weight in religious unity");
static FACTOR: CheckedCall<4> = CheckedCall::direct(0xfdf748, "e8 23 13 32 ff", "Tolerance factor in religious unity");
static CHANGE: CheckedCall<3> = CheckedCall::direct(0xfdf7d2, "e8 09 50 3d ff", "Religious unity after conversion");
static CHANGE_TEXT: CheckedCall<5> = CheckedCall::direct(0xfdf8d4, "e8 b7 c5 4d 00", "Signed religious unity change");
static CHANGE_LABEL: CheckedCall<2> = CheckedCall::direct(0xfe084c, "e8 af d2 4d 00", "Religious unity change in the province list");
static RECALL: CheckedCall<3> = CheckedCall::direct(0xfdfe21, "e8 ea c6 36 ff", "Recall the missionary in a province");
static BASE: CheckedCall<3> = CheckedCall::direct(0xfdffb5, "e8 d6 c8 36 ff", "Base yearly missionary maintenance");
static MAINTENANCE: CheckedCall<3> = CheckedCall::direct(0xfe0249, "e8 92 c8 36 ff", "Modifiers to missionary maintenance");

pub fn points() -> Vec<Point> {
    vec![
        DURATION.point(), WEIGHT.point(), FACTOR.point(), CHANGE.point(), CHANGE_TEXT.point(), CHANGE_LABEL.point(),
        RECALL.point(), BASE.point(), MAINTENANCE.point(),
        Point::keep(0xfdfcb2, "48 81 c1 90 02 00 00", "Religion's country modifiers").uses(&[Religion::COUNTRY_MODIFIERS]),
        Point::keep(0xfdfd17, "48 81 c1 20 01 00 00", "Religion's province modifiers").uses(&[Religion::PROVINCE_MODIFIERS]),
        Point::keep(0xfdfedd, "48 8d 15 14 68 34 01", "Missionary progress separator").uses(&[PROGRESS_SEPARATOR]),
        Point::keep(MAY_SEND, "4c 8b dc 49 89 5b 08 49 89 6b 10 49 89 73 18 49 89 7b 20", "may send a missionary"),
        Point::keep(WHY_NOT, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55 41 54 41 55 41 56 41 57 48 8d 6c 24 c9 48 81 ec", "why no missionary"),
        Point::keep(UPKEEP, "40 53 56 57 41 56 48 83 ec 28 49 8b f0 4c 8b f2 48 8b d9", "missionary upkeep"),
        // The province's constructions, walked for the missionary's.
        Point::keep(0xa1a320usize, "40 53 48 83 ec 20 48 8b 99 d8 04 00 00 48 85 db 74 16 48 8b 0b 48 8b 5b 10 48 8b 01 ff 50 70 3c 05", "has a missionary"),
        Point::keep(CONSTRUCTION, "48 89 5c 24 08 57 48 83 ec 20 48 8b 99 d8 04 00 00 48 85 db 74 23 66 66 0f 1f 84 00 00 00 00 00 48 8b 3b 48 8b 5b 10 48 8b cf 48 8b 07 ff 50 70 3c 05", "missionary construction"),
        // The missionary command's check compares the construction's country
        // with the sender's.
        Point::keep(0xaab0c5usize, "48 8b 88 80 00 00 00", "missionary's country").uses(&[SENDER]),
        // The send missionary tooltip's upkeep a month.
        Point::keep(0x1206e80usize, "48 63 8e dc 0e 00 00", "missionary upkeep factor").uses(&[UPKEEP_FACTOR]),
        Point::keep(0x13797e3usize, "49 8b 45 20 48 63 88 94 08 00 00", "missionary progress").uses(&[NativeProvince::MISSIONARY_PROGRESS]),
        // The automatic missionaries command's execute.
        Point::keep(0x2bf79busize, "41 8b 91 a0 14 00 00", "automatic missionaries").uses(&[AUTOMATIC]),
    ]
}

/// The command the province view's button posts: sending the player's
/// missionary to the province, or recalling it.
pub fn written(owner: Tag, player: Tag, province: u32, recall: bool) -> String {
    let send = Block::new().tag("country", owner.letters()).tag("owned_by", player.letters()).word("location", province);
    write("send_missionary", if recall { send.word("cancel", "yes") } else { send })
}

fn automate(player: Tag, assign: bool) -> String {
    let fields = Block::new().tag("country", player.letters());
    write("automate_missionary_command", if assign { fields.word("value", "yes") } else { fields })
}

pub(super) fn automatic(m: &Memory, ctx: &Ctx) -> GResult<Automatic> {
    let total = envoys::published_count(m, ctx.country, envoys::Kind::Missionary)?.total;
    let count = ctx.country.automatic_missionaries(m)?.max(0) as u32;
    if count > 1_000 {
        return Err("automatic missionary count exceeds the envoy limit".to_owned().into());
    }
    Ok(Automatic {
        title: localized(m, "AUTOMATIC_MISSIONARY_TITLE")?,
        tip: Tip::from(localized(m, "AUTOMATIC_MISSIONARY_TITLE_TT")?),
        count,
        assign: Choice::new(localized(m, "AUTOMATIC_MISSIONARY_BUTTON_TT")?, GameText::empty(), (count < total).then(|| automate(ctx.player, true)))?,
        remove: Choice::new(localized(m, "AUTOMATIC_MISSIONARY_TOOLTIP")?, GameText::empty(), (count > 0).then(|| automate(ctx.player, false)))?,
    })
}

fn religion_tip(m: &Memory, religion: Religion) -> GResult<Tip> {
    let mut delayed = Vec::new();
    for modifiers in [religion.country_modifiers(), religion.province_modifiers()] {
        delayed.extend(modifier_lines(m, modifiers.addr(), false)?.into_bytes());
        delayed.push(b'\n');
    }
    Ok(Tip::new(text(religion.name().read(m)?)?, trim(m, &delayed)?))
}

fn contribution(weight: i32, factor: i32, total: i32) -> String {
    // The row truncates to two places after calculating the ratio in thousandths.
    let weighted = ((i64::from(weight) * i64::from(factor) / 1000) as i32).wrapping_mul(100);
    let raw = if total == 0 { -1 } else { (i64::from(weighted) * 1000 / i64::from(total)) as i32 };
    let sign = if raw < 0 { "-" } else { "" };
    let magnitude = raw.unsigned_abs();
    format!("{sign}{}.{:02}%", magnitude / 1000, magnitude % 1000 / 10)
}

fn unity_tip(m: &Memory, owner: Country, p: Province, religion: Religion, name: &GameText) -> GResult<Tip> {
    let mut weight = 0i32;
    let mut factor = 0i32;
    WEIGHT.target().call(m, [p.addr(), &raw mut weight as usize])?;
    FACTOR.target().call(m, [owner.addr(), &raw mut factor as usize, p.addr(), religion.addr()])?;
    let current = contribution(weight, factor, owner.unity_weight(m)?);
    let mut change = 0i32;
    CHANGE.target().call(m, [owner.addr(), &raw mut change as usize, p.addr()])?;
    let (_, delta) = game_string::written(m, |out| CHANGE_TEXT.target().call(m, [out, &raw const change as usize, 2, 1, 1]))?;
    Ok(Tip::from(economy::localized(m, c"UNITY_IMPACT", [(c"NAME", Text(name.as_bytes())), (c"CHANGE", Text(&delta)), (c"CURR", Text(current.as_bytes()))])?))
}

fn maintenance(m: &Memory, country: Country, p: Province) -> GResult<GameText> {
    let mut base = 0i32;
    BASE.target().call(m, [country.addr(), &raw mut base as usize, p.addr()])?;
    let (_, modifiers) = game_string::written(m, |out| MAINTENANCE.target().call(m, [country.addr(), p.addr(), out]))?;
    let mut bytes = economy::localized(m, c"CONFIRMMISSION_MAINTENANCE_COST_BASE", [(c"COST", Fixed(base / 12))])?.into_bytes();
    bytes.push(b'\n');
    if !modifiers.is_empty() {
        bytes.extend(localized(m, "CONFIRMMISSION_MAINTENANCE_COST_MODIFIED_BY")?.as_bytes());
        bytes.push(b'\n');
        bytes.extend(modifiers);
    }
    trim(m, &bytes)
}

fn duration(m: &Memory, country: Country, p: Province, active: bool, months: &mut i32) -> GResult<Tip> {
    let (_, lines) =
        game_string::written(m, |out| DURATION.target().call(m, [country.addr(), std::ptr::from_mut(months) as usize, p.addr(), out, usize::from(active)]))?;
    Ok(Tip::from(trim(m, &lines)?))
}

pub(super) fn province(m: &Memory, ctx: &Ctx, owner: Country, p: Province, religion: Religion, sender: Option<Tag>) -> GResult<Conversion> {
    let mut months = 0i32;
    let time_tip = duration(m, ctx.country, p, false, &mut months)?;
    let time = if months > 0 { number(months / 1000)? } else { number("---")? };
    let mut change = 0i32;
    CHANGE.target().call(m, [ctx.country.addr(), &raw mut change as usize, p.addr()])?;
    let percent = change.wrapping_mul(100);
    let (_, unity) = game_string::written(m, |out| CHANGE_LABEL.target().call(m, [out, &raw const percent as usize]))?;
    let name = province_name(m, p)?;
    let id = p.id(m)? as u32;
    let country = ctx.country.addr();
    let tag = owner.tag(m)?;
    let mut progress = None;
    let mut progress_tip = Tip::default();
    let caption;
    let mut yearly = 0i32;
    UPKEEP.call(m, [country, &raw mut yearly as usize, p.addr()])?;
    let upkeep = (i64::from(yearly) * i64::from(ctx.country.missionary_maintenance(m)?) / 1000) as i32;
    let send = if let Some(sender) = sender {
        let recall = sender.index() == ctx.player.index();
        let main = if recall {
            text(game_string::written(m, |out| RECALL.target().call(m, [country, out, p.addr()]))?.1)?
        } else {
            let sender_name = COUNTRY_NAME.call(m, [&raw const sender.0 as usize, 0, 0, 0])?;
            let other = game_string::read(m, sender_name)?;
            economy::localized(m, c"MISSIONARY_PROGRESS_OTHER", [(c"COUNTRY", Text(&other)), (c"PROVINCE", Text(name.as_bytes()))])?
        };
        let raw = p.missionary_progress(m)?;
        progress = Some(raw.clamp(0, 100_000));
        let status = economy::localized(m, c"MISSIONARY_PROGRESS", [(c"VAL", Fixed(raw / 100))])?;
        let separator = game_string::read(m, m.at(PROGRESS_SEPARATOR))?;
        let sender = crate::country(m, ctx, sender)?;
        progress_tip = Tip::new(text([main.as_bytes(), &separator, status.as_bytes()].concat())?, duration(m, sender, p, true, &mut months)?.main);
        caption = localized(m, "CANCEL")?;
        let mut choice = Choice::new(main, GameText::empty(), recall.then(|| written(tag, ctx.player, id, true)))?;
        if recall {
            let prompt = crate::domain::provinces::prompts::missionary(m, ctx.country, p, name.as_bytes(), true)?;
            choice = choice.confirmed(prompt.title, prompt.body);
        }
        choice
    } else if MAY_SEND.call(m, [country, p.addr()])? as u8 != 0 {
        let monthly = upkeep / 12;
        caption = economy::localized(m, c"PW_SEND_MISSIONARY_COST", [(c"COST", Fixed(monthly))])?;
        let cost = economy::localized(m, c"CONFIRMMISSION_MAINTENANCE_COST", [(c"COST", Fixed(monthly))])?;
        let delayed = text([cost.as_bytes(), b"\n\n", maintenance(m, ctx.country, p)?.as_bytes()].concat())?;
        let prompt = crate::domain::provinces::prompts::missionary(m, ctx.country, p, name.as_bytes(), false)?;
        Choice::new(localized(m, "CLICK_TO_SEND_MISSIONARY")?, delayed, Some(written(tag, ctx.player, id, false)))?.confirmed(prompt.title, prompt.body)
    } else {
        caption = localized(m, "SEND")?;
        let (_, why) = game_string::written(m, |out| WHY_NOT.call(m, [country, out, p.addr()]))?;
        Choice::new(text(why)?, GameText::empty(), None)?
    };
    Ok(Conversion {
        id: u64::from(id),
        months,
        upkeep,
        unity_change: change,
        unity_tip: unity_tip(m, owner, p, religion, &name)?,
        unity: text(unity)?,
        name,
        religion: religion_tip(m, religion)?,
        frame: religion.icon(m)?,
        time,
        time_tip,
        caption,
        send,
        progress,
        progress_tip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_missionaries_only_write_value_for_an_increase() {
        let eng = Tag(u64::from_le_bytes(*b"ENG\0\0\0\0\0"));
        assert_eq!(automate(eng, true), r#"automate_missionary_command={ country="ENG" value=yes }"#);
        assert_eq!(automate(eng, false), r#"automate_missionary_command={ country="ENG" }"#);
    }

    #[test]
    fn current_unity_is_truncated_before_display() {
        assert_eq!(contribution(12345, 500, 20000), "30.86%");
        assert_eq!(contribution(1000, 1000, 3000), "33.33%");
        assert_eq!(contribution(1000, 1000, 0), "-0.00%");
    }

    #[test]
    fn conversion_rows_charge_the_captions_and_both_parts_of_each_tip() {
        let tip = Tip::new(number(1).unwrap(), number(12).unwrap());
        let send = Choice::new(tip.main.clone(), tip.delayed.clone(), Some("order".into())).unwrap();
        let row = Conversion {
            id: 2,
            months: 0,
            upkeep: 0,
            unity_change: 0,
            name: number(1).unwrap(),
            religion: tip.clone(),
            frame: 3,
            unity: number(1).unwrap(),
            unity_tip: tip.clone(),
            time: number(1).unwrap(),
            time_tip: tip.clone(),
            caption: number(1).unwrap(),
            send,
            progress: Some(0),
            progress_tip: tip,
        };
        assert_eq!(row.bytes(), 4 + 5 * 3 + 5);
    }
}
