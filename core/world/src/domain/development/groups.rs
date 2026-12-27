use super::*;
use crate::domain::CheckedCall;
use crate::economy::{
    localized,
    Value::{Fixed, Integer, Text},
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::NEXT_MONTH_YEAR, gui::functions::ADD_MONTHS, IdeaGroup, NamedModifier, RouteOptions},
    points::GameFunction,
};
use std::collections::HashMap;

const TEXTURE: GameFunction<3> = GameFunction::at(0x8ef620);
const POLICIES: GameFunction<2> = GameFunction::at(0x84faa0);
const GROUP_NAME: usize = 8;
const GROUP_VISIBLE: usize = 0x18;
const MODIFIER_NAME: usize = 0x40;
const MODIFIER_LINES: usize = 0x50;
const IDEA_DESCRIPTION: usize = 0x88;
const ON_TAKEN: usize = 0x1a8;
const ON_REMOVED: usize = 0x1e0;
const FIRST_PICKS: usize = 0x25e0;
const IDEA_NUMBER: usize = 0x150;
const FREE_IDEA: usize = 0x98;
const SPECIAL_IDEA: usize = 0xa0;
const BUY_RELIGIOUS_IDEA: usize = 31;
const REFUND: usize = 0x233e510;
const BASE_PRICE: usize = 0x233e514;
const REFORM_KEY: usize = 0x5e8;
static RELIGIOUS_REFORMS: CheckedCall<0> = CheckedCall::direct(0xf9f5fc, "e8 bf 63 9d ff", "Religious idea purchase text enabled");
static IDEA_KNOWN: CheckedCall<2> = CheckedCall::direct(0xf9f9be, "e8 5d c7 8a ff", "Idea past its innovativeness grace period");
static ABANDON_TEXT: CheckedCall<10> = CheckedCall::direct(0xfa013e, "e8 ed a7 00 00", "Format the idea group refund");
static POWER_NAME: CheckedCall<2> = CheckedCall::direct(0xfa17b9, "e8 32 7a aa ff", "Power name for buying an idea");
static POWER_SYMBOL: CheckedCall<2> = CheckedCall::direct(0xfa15ed, "e8 8e 7c aa ff", "Power symbol for buying an idea");
static FIRST_PICK: CheckedCall<3> = CheckedCall::direct(0xfa1abc, "e8 6f a7 8a ff", "Date an idea was first picked");
static SET_DAY: CheckedCall<2> = CheckedCall::direct(0xfa15b1, "e8 5a 67 52 00", "Start of the month an idea is affordable");
static CAN_BUY: CheckedCall<2> = CheckedCall::direct(0xfa156b, "e8 e0 e1 8a ff", "Idea purchase conditions");
static CONDITIONS: CheckedCall<6> = CheckedCall::direct(0xfa19fa, "e8 61 68 bf ff", "Explain idea purchase conditions");
static CATEGORY_LIMIT: CheckedCall<3> = CheckedCall::direct(0xfa61d0, "e8 5b 92 8a ff", "Idea group category limit");
static PERCENTAGE: CheckedCall<4> = CheckedCall::direct(0xfa3fd9, "e8 42 86 51 00", "Idea group refund percentage");
const ICONS: usize = 0xe0;
const SLOTS: usize = 0x18;
const NATIONAL: usize = 0x26d0;
const PER_IDEA: usize = 0x233e18c;
const TRADITIONS: usize = 0x350;
const BONUS: usize = 0x138;
pub(in crate::domain) const DESCRIPTIONS: usize = 0xf8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf9fcc3usize, "ba 1f 00 00 00", "Special idea spending category on acceptance").uses(&[BUY_RELIGIOUS_IDEA]),
        RELIGIOUS_REFORMS.point(),
        IDEA_KNOWN.point(),
        ABANDON_TEXT.point(),
        Point::keep(0xf9f605usize, "48 8d 93 e8 05 00 00", "Religion's idea confirmation key").uses(&[REFORM_KEY]),
        Point::keep(TEXTURE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Resolve a modifier texture path"),
        Point::keep(0x8ef774usize, "4c 03 86 e0 00 00 00", "Modifier icon key vector").uses(&[ICONS]),
        Point::keep(0x32e2f7usize, "48 8b 81 40 24 00 00 3b 50 18", "Idea slots from technology").uses(&[Country::TECHNOLOGY, SLOTS]),
        Point::keep(0xfa836busize, "49 8b 95 d0 26 00 00", "Override national ideas").uses(&[NATIONAL]),
        Point::keep(0xfa6f58usize, "8b 42 08", "Number of national ideas").uses(&[Country::IDEA_GROUP_COUNT]),
        Point::keep(0xfa7e5fusize, "8b 0d 27 63 39 01", "Purchased ideas per national idea").uses(&[PER_IDEA]),
        Point::keep(0xfa70d1usize, "4d 8d b4 24 50 03 00 00", "Traditions modifier").uses(&[TRADITIONS]),
        Point::keep(0xfa7d16usize, "49 8d 8f 38 01 00 00", "Ambition modifier").uses(&[BONUS]),
        Point::keep(0xe1d460usize, "48 03 91 f8 00 00 00", "Formatted modifier descriptions").uses(&[DESCRIPTIONS]),
        Point::keep(POLICIES, "48 89 54 24 10 55 53 56 57 41 54 41 55 41 56 41", "Policies unlocked by an idea group"),
        Point::keep(0xfa99f4usize, "4c 8b 41 08", "Idea group name").uses(&[GROUP_NAME]),
        Point::keep(0xfa9f01usize, "ff 50 18", "Idea group picker visibility").uses(&[GROUP_VISIBLE]),
        Point::keep(0xf9ebe3usize, "ff 50 40", "Idea name").uses(&[MODIFIER_NAME]),
        Point::keep(0xf9ed4cusize, "ff 90 88 00 00 00", "Idea description for a country").uses(&[IDEA_DESCRIPTION]),
        Point::keep(0xf9eddausize, "ff 50 50", "Idea modifier lines").uses(&[MODIFIER_LINES]),
        Point::keep(0xf9ee8eusize, "48 81 c1 a8 01 00 00", "Effect of taking an idea").uses(&[ON_TAKEN]),
        Point::keep(0xfa3a06usize, "48 81 c1 e0 01 00 00", "Effect of removing an idea").uses(&[ON_REMOVED]),
        Point::keep(0xfa1ab5usize, "48 8b 88 e0 25 00 00", "World history of idea purchases").uses(&[FIRST_PICKS]),
        Point::keep(0xfa1aa3usize, "44 8b 80 50 01 00 00", "Idea number in purchase history").uses(&[IDEA_NUMBER]),
        Point::keep(0xfa1149usize, "ff 90 a0 00 00 00", "Special idea predicate").uses(&[SPECIAL_IDEA]),
        Point::keep(0xfa115eusize, "ff 90 98 00 00 00", "Free idea predicate").uses(&[FREE_IDEA]),
        Point::keep(0xfa3fb8usize, "8b 05 52 a5 39 01", "Share of idea cost refunded").uses(&[REFUND]),
        Point::keep(0xfa394busize, "69 05 bf ab 39 01 e8 03 00 00", "Base idea price for refunds").uses(&[BASE_PRICE]),
        POWER_NAME.point(),
        POWER_SYMBOL.point(),
        FIRST_PICK.point(),
        SET_DAY.point(),
        CAN_BUY.point(),
        CONDITIONS.point(),
        CATEGORY_LIMIT.point(),
        PERCENTAGE.point(),
    ]
}
pub(super) fn index(m: &Memory, g: &ideas::Group) -> GResult<i32> {
    Ok(m.i32(g.handle.addr() + ideas::group::INDEX)?)
}

pub(super) fn special_idea(m: &Memory, idea: usize) -> GResult<bool> {
    Ok(m.call(m.vslot(idea, SPECIAL_IDEA)?, &[idea])? as u8 != 0)
}

pub(super) fn spending_category(special: bool) -> i32 {
    if special {
        BUY_RELIGIOUS_IDEA as i32
    } else {
        ideas::BUY_IDEA
    }
}

pub(in crate::domain) fn texture_count(m: &Memory, modifier: usize) -> GResult<usize> {
    let first = m.ptr(modifier + ICONS)?;
    Ok(containers::span(first, m.ptr(modifier + ICONS + 8)?, game_string::OBJECT, 256)?)
}

pub(in crate::domain) fn texture(m: &Memory, modifier: usize, index: usize) -> GResult<GameText> {
    if index >= texture_count(m, modifier)? {
        return Ok(GameText::empty());
    }
    text(game_string::written(m, |out| TEXTURE.call(m, [modifier, out, index]))?.1)
}

fn description(m: &Memory, modifier: usize) -> GResult<GameText> {
    let at = modifier + DESCRIPTIONS;
    let start = m.ptr(at)?;
    let count = containers::span(start, m.ptr(at + 8)?, game_string::OBJECT, 256)?;
    let mut out = Vec::new();
    for i in 0..count {
        let line = game_string::read(m, start + i * game_string::OBJECT)?;
        if !out.is_empty() {
            out.push(b'\n')
        }
        out.extend(line);
    }
    text(out)
}

pub(in crate::domain) fn modifier_name(m: &Memory, at: usize) -> GResult<GameText> {
    let name = m.call(m.vslot(at, MODIFIER_NAME)?, &[at])?;
    text(game_string::read(m, name)?)
}

pub(in crate::domain) fn modifier_lines(m: &Memory, at: usize, individual: bool) -> GResult<GameText> {
    let method = m.vslot(at, MODIFIER_LINES)?;
    text(game_string::written(m, |out| m.call(method, &[at, out, 0, 0, 0, RouteOptions::NO_TAG as usize, usize::from(individual)]))?.1)
}

fn national_tip(m: &Memory, at: usize, group: &Group) -> GResult<Tip> {
    let traditions = format_text(
        m,
        c"CV_OUR_UNIQUE",
        &[(c"NAME", modifier_name(m, at + TRADITIONS)?.as_bytes()), (c"EFFECT", modifier_lines(m, at + TRADITIONS, false)?.as_bytes())],
    )?;
    let (key, name) = if group.unlocked < group.ideas.len() {
        (c"CV_UNIQUE_WHENFINISHED", group.name.clone())
    } else {
        (c"CV_UNIQUE_FINISHED", modifier_name(m, at + BONUS)?)
    };
    // Both ambition keys include the initial line break.
    let ambition = format_text(m, key, &[(c"NAME", name.as_bytes()), (c"EFFECT", modifier_lines(m, at + BONUS, false)?.as_bytes())])?;
    Ok(Tip::new(text([traditions.as_bytes(), ambition.as_bytes()].concat())?, group.category_tip.delayed.clone()))
}

fn newline(bytes: &mut Vec<u8>) {
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
}

fn idea_main(name: &GameText, description: &[u8], modifiers: &GameText, taken_group: bool) -> GResult<GameText> {
    // The purchase row resets to white. The picker and national row
    // restore the previous color and only add missing line breaks.
    let end = if taken_group { b"\xa7W\n" } else { b"\xa7!\n" };
    let mut main = [b"\xa7Y".as_slice(), name.as_bytes(), end, description].concat();
    if taken_group {
        main.push(b'\n');
    } else {
        newline(&mut main);
    }
    main.extend_from_slice(modifiers.as_bytes());
    text(main)
}

fn idea_title(m: &Memory, name: &GameText) -> GResult<GameText> {
    localized(m, c"CV_UNLOCK_IDEA_DIALOG_TITLE", [(c"NAME", Text(name.as_bytes()))])
}

// Both the ideas page and the religious reforms window open the same dialog.
// Its special branch takes the description key from the country's religion.
pub(in crate::domain) fn religious_idea_prompt(m: &Memory, country: Country, name: &GameText) -> GResult<ConfirmPrompt> {
    let title = idea_title(m, name)?;
    let key = if RELIGIOUS_REFORMS.target().call(m, [])? as u8 != 0 {
        let religion = country.state_religion(m)?.ok_or_else(|| "missing state religion".to_string())?;
        game_string::key(m, religion.addr() + REFORM_KEY)?
    } else {
        String::new()
    };
    let key = CString::new(key).map_err(|_| "invalid religious idea key".to_string())?;
    let body = localized(m, &key, [(c"NAME", Text(name.as_bytes()))])?;
    Ok(ConfirmPrompt { title, body })
}

struct Capture<'a> {
    m: &'a Memory,
    ctx: &'a World,
    country: Country,
    actor: Tag,
    indices: HashMap<usize, u32>,
    free: bool,
}

struct Price {
    points: i32,
    progress: i32,
    progress_tip: GameText,
    purchase_tip: GameText,
    show_breakdown: bool,
}

#[derive(Clone, Copy)]
enum Mode {
    National(usize),
    Taken(usize),
    Choice,
}
impl Capture<'_> {
    fn innovation(&self, idea: usize, bought: bool, next: bool, delayed: &mut Vec<u8>) -> GResult<()> {
        let m = self.m;
        if crate::commands::movement::SETTING.call(m, [m.at(research::INNOVATION_ACTIVE)])? as u8 == 0 {
            return Ok(());
        }
        let history = m.ptr(self.ctx.world.addr() + FIRST_PICKS)?;
        if history == 0 {
            return Err("missing idea purchase history".to_string().into());
        }
        let mut first = 0i32;
        FIRST_PICK.target().call(m, [history, std::ptr::from_mut(&mut first) as usize, m.u32(idea + IDEA_NUMBER)? as usize])?;
        let days = m.i32(m.at(research::GRACE_DAYS))?.wrapping_add(first.div_euclid(24) - self.ctx.date.div_euclid(24));
        newline(delayed);
        if !bought
            && (first == NamedModifier::NEVER || days >= 0)
            && m.call(m.vslot(idea, SPECIAL_IDEA)?, &[idea])? as u8 == 0
            && m.call(m.vslot(idea, FREE_IDEA)?, &[idea])? as u8 == 0
        {
            let rate = crate::modifiers::value(m, crate::modifiers::values(m, self.country.addr())?, research::INNOVATION_GAIN as i32)?;
            let gain = i64::from(m.i32(m.at(research::FIRST_IDEA))?) * i64::from(rate.wrapping_add(1000)) / 1000;
            delayed.extend_from_slice(localized(m, c"IDEA_WILL_INCREASE_INNOVATIVENESS", [(c"VAL", Fixed(gain as i32))])?.as_bytes());
        }
        if next && first != NamedModifier::NEVER {
            if days > 0 {
                delayed.extend_from_slice(localized(m, c"IDEA_INNOVATIVENESS_DAYS_LEFT", [(c"DAYS", Integer(days))])?.as_bytes());
            }
            let (_, date) = game_string::written(m, |out| research::RECORD_DATE.call(m, [std::ptr::from_ref(&first) as usize, out]))?;
            delayed.extend_from_slice(format_text(m, c"IDEA_INNOVATIVENESS_DATE", &[(c"DATE", &date)])?.as_bytes());
        }
        Ok(())
    }

    fn price(&self, kind: PowerKind, spend: &mut power::Spending) -> GResult<Price> {
        let m = self.m;
        let price = spend.cost(m, self.actor)?;
        let cost = price.wrapping_mul(1000);
        let have = power::points_of(m, self.country.addr(), kind)?;
        let progress = if price <= 0 { 100 } else { (have.saturating_mul(100) / price).clamp(0, 100) };
        let months = technology::MONTHS_UNTIL.call(m, [self.country.addr(), std::ptr::from_ref(&cost) as usize, kind as usize])? as i32;
        let amount = price.to_string();
        let (progress_tip, purchase_tip) = if months > 0 {
            let mut day = self.ctx.date;
            let at = std::ptr::from_mut(&mut day) as usize;
            ADD_MONTHS.call(m, [at, months as usize])?;
            SET_DAY.target().call(m, [at, 0])?;
            let (_, date) = game_string::written(m, |out| NEXT_MONTH_YEAR.call(m, [at, out]))?;
            let (_, symbol) = game_string::written(m, |out| POWER_SYMBOL.target().call(m, [out, kind as usize]))?;
            // The progress bar passes decimal strings, the button typed values.
            let bar = format_text(
                m,
                c"CV_IDEA_UNLOCK_NOPOWER",
                &[(c"TYPE", &symbol), (c"POWER_COST", amount.as_bytes()), (c"POWER_AVAILABLE", have.to_string().as_bytes()), (c"DATE", &date)],
            )?;
            let button = localized(
                m,
                c"CV_IDEA_UNLOCK_NOPOWER",
                [(c"TYPE", Text(&symbol)), (c"POWER_COST", Fixed(cost)), (c"POWER_AVAILABLE", Integer(have)), (c"DATE", Text(&date))],
            )?;
            (bar, button)
        } else {
            let (_, name) = game_string::written(m, |out| POWER_NAME.target().call(m, [out, kind as usize]))?;
            let tip = format_text(m, c"BUILD_POWER_DESC2", &[(c"VAL", amount.as_bytes()), (c"TYPE", &name)])?;
            (tip.clone(), tip)
        };
        Ok(Price { points: price, progress, progress_tip, purchase_tip, show_breakdown: months <= 0 })
    }

    fn purchase(&self, group: usize, spend: &mut power::Spending, price: &Price) -> GResult<Vec<u8>> {
        let m = self.m;
        let mut delayed = Vec::new();
        if price.points > 0 {
            delayed.extend_from_slice(price.purchase_tip.as_bytes());
            if price.show_breakdown {
                delayed.push(b'\n');
                let (_, breakdown) = game_string::written(m, |out| power::COST.call(m, [std::ptr::from_mut(spend) as usize, self.actor.0 as usize, out, 0]))?;
                delayed.extend(breakdown);
            }
        }
        if CAN_BUY.target().call(m, [group, self.actor.0 as usize])? as u8 == 0 {
            if price.points > 0 {
                delayed.extend_from_slice(b"\n\n");
            }
            delayed.extend_from_slice(loc(m, "IDEA_GROUP_CANNOT_TAKE")?.as_bytes());
            let (_from, mut scope) = crate::conditions::Scope::with_country_from(m, self.actor, self.actor)?;
            delayed.extend(game_string::written(m, |out| CONDITIONS.target().call(m, [group + ideas::group::CAN_BUY, out, scope.address(), 0, 0, 0]))?.1);
        }
        Ok(delayed)
    }

    fn buy_prompt(&self, idea: usize, special: bool, name: &GameText, kind: PowerKind, spend: &mut power::Spending, price: i32) -> GResult<ConfirmPrompt> {
        let m = self.m;
        if special {
            return religious_idea_prompt(m, self.country, name);
        }
        let title = idea_title(m, name)?;
        let base = format_text(
            m,
            c"CV_UNLOCK_IDEA_DIALOG_DESC",
            &[(c"NAME", name.as_bytes()), (c"POWER_COST", price.to_string().as_bytes()), (c"TYPE", research::power_name(m, kind)?.as_bytes())],
        )?;
        let mut body = game_string::with_string(m, base.as_bytes(), |out| {
            power::COST.call(m, [std::ptr::from_mut(spend) as usize, self.actor.0 as usize, out, 0])?;
            game_string::read(m, out)
        })?;
        if crate::commands::movement::SETTING.call(m, [m.at(research::INNOVATION_ACTIVE)])? as u8 != 0 && m.call(m.vslot(idea, FREE_IDEA)?, &[idea])? as u8 == 0
        {
            let history = m.ptr(self.ctx.world.addr() + FIRST_PICKS)?;
            if history != 0 && IDEA_KNOWN.target().call(m, [history, m.u32(idea + IDEA_NUMBER)? as usize])? as u8 == 0 {
                let rate = crate::modifiers::value(m, crate::modifiers::values(m, self.country.addr())?, research::INNOVATION_GAIN as i32)?;
                let gain = i64::from(m.i32(m.at(research::FIRST_IDEA))?) * i64::from(rate.wrapping_add(1000)) / 1000;
                newline(&mut body);
                body.extend_from_slice(localized(m, c"IDEA_WILL_INCREASE_INNOVATIVENESS", [(c"VAL", Fixed(gain as i32))])?.as_bytes());
            }
        }
        Ok(ConfirmPrompt { title, body: text(body)? })
    }

    fn abandon(&self, g: &ideas::Group, name: &GameText, count: usize, kind: PowerKind) -> GResult<(Tip, ConfirmPrompt)> {
        let m = self.m;
        let share = m.i32(m.at(REFUND))?;
        let price = m.i32(m.at(BASE_PRICE))?;
        let paid = price.wrapping_mul(1000).wrapping_mul(count as i32);
        let refund_milli = (i64::from(paid) * i64::from(share) / 1000) as i32;
        let value = refund_milli / 1000;
        let power = loc(
            m,
            match kind {
                PowerKind::Adm => "ADM_POWER",
                PowerKind::Dip => "DIP_POWER",
                PowerKind::Mil => "MIL_POWER",
            },
        )?;
        let refund = localized(m, c"ABANDON_IDEA_GROUP_REFUND", [(c"VALUE", Integer(value)), (c"POWER", Text(power.as_bytes()))])?;
        let main = lines(&[&loc(m, "ABANDON_IDEA_GROUP_TITLE")?, &refund])?;
        let (_, percentage) = game_string::written(m, |out| PERCENTAGE.target().call(m, [out, std::ptr::from_ref(&share) as usize, 2, 1]))?;
        let mut delayed = format_text(m, c"ABANDON_IDEA_GROUP_DELAYED", &[(c"PERCENTAGE", &percentage)])?.as_bytes().to_vec();
        let mut removed = Vec::new();
        for &idea in g.ideas.iter().take(count) {
            let effect = effect_lines(m, self.actor, idea + ON_REMOVED)?;
            if !effect.is_empty() {
                newline(&mut removed);
                removed.extend_from_slice(effect.as_bytes());
            }
        }
        if !removed.is_empty() {
            newline(&mut delayed);
            delayed.extend_from_slice(format_text(m, c"IDEA_GROUP_REMOVED_EFFECT", &[(c"EFFECT", &removed)])?.as_bytes());
        }
        let title = format_text(m, c"CV_ABANDON_IDEA_GROUP_DIALOG_TITLE", &[(c"NAME", name.as_bytes())])?;
        // The formatter moves both of the temporary display strings into
        // its localisation arguments. Each string owns its storage.
        let body = game_string::with_string(m, name.as_bytes(), |name| {
            game_string::with_string(m, &percentage, |percentage| {
                game_string::with_string(m, power.as_bytes(), |power| {
                    game_string::written(m, |out| {
                        ABANDON_TEXT.target().call(m, [out, 0, 0, name, 0, percentage, 0, &raw const refund_milli as usize, 0, power])
                    })
                    .map(|r| r.1)
                })
            })
        })?;
        Ok((Tip::new(main, text(delayed)?), ConfirmPrompt { title, body: text(body)? }))
    }

    fn group(&self, g: &ideas::Group, mode: Mode) -> GResult<Group> {
        let m = self.m;
        let index = index(m, g)?;
        let kind = ideas::power_of(g.category);
        let at = g.handle.addr();
        let group_name = m.vslot(at, GROUP_NAME)?;
        let name = text(game_string::written(m, |out| m.call(group_name, &[at, out]))?.1)?;
        let unlocked = match mode {
            Mode::National(n) | Mode::Taken(n) => n,
            Mode::Choice => 0,
        };
        let taken_group = matches!(mode, Mode::Taken(_));
        let choice = matches!(mode, Mode::Choice);
        let (limited, reason) =
            if choice { game_string::written(m, |out| CATEGORY_LIMIT.target().call(m, [at, self.actor.0 as usize, out]))? } else { (0, Vec::new()) };
        let raw_policies = game_string::written(m, |out| POLICIES.call(m, [at, out]))?.1;
        let trimmed_policies = trim_tooltip_whitespace(&raw_policies);
        let policies = text(trimmed_policies)?;
        let category_tip = Tip::new(text([name.as_bytes(), &reason].concat())?, policies.clone());
        let (_, power) = game_string::written(m, |out| POWER_NAME.target().call(m, [out, kind as usize]))?;
        let mut cost = format_text(m, c"IDEA_GROUP_NEEDS", &[(c"POW", &power)])?.as_bytes().to_vec();
        if choice {
            cost.extend_from_slice(loc(m, "IDEA_GROUP_STACKING_WARNING")?.as_bytes());
            cost.extend_from_slice(&reason);
        }
        let cost = text(cost)?;
        let mut progress = 100;
        let mut progress_tip = GameText::empty();
        let mut items = Vec::new();
        for (position, &idea) in g.ideas.iter().enumerate() {
            let Some(&id) = self.indices.get(&idea) else { continue };
            let name = modifier_name(m, idea)?;
            let describe = m.vslot(idea, IDEA_DESCRIPTION)?;
            let (_, desc) = game_string::written(m, |out| m.call(describe, &[idea, out, self.actor.0 as usize]))?;
            let mut tooltip = idea_main(&name, &desc, &modifier_lines(m, idea, !taken_group)?, taken_group)?;
            if choice && !reason.is_empty() {
                tooltip = text([tooltip.as_bytes(), &reason].concat())?;
            }
            let next = taken_group && position == unlocked;
            let mut delayed = Vec::new();
            let mut special = false;
            let mut allowed = false;
            let mut confirm = None;
            // The row writes its shared bar once per idea. The last write
            // remains visible even when a different idea is next.
            let last = taken_group && position + 1 == g.ideas.len() && unlocked < g.ideas.len();
            if next || last {
                special = special_idea(m, idea)?;
                let mut spend = power::Spending::new(m, spending_category(special), kind, id as i32)?;
                let price = self.price(kind, &mut spend)?;
                if next {
                    delayed = self.purchase(at, &mut spend, &price)?;
                    allowed = spend.allowed(m, self.actor)?;
                    if allowed {
                        confirm = Some(self.buy_prompt(idea, special, &name, kind, &mut spend, price.points)?);
                    }
                }
                if last {
                    progress = price.progress;
                    progress_tip = price.progress_tip;
                }
            }
            if taken_group {
                self.innovation(idea, position < unlocked, next, &mut delayed)?;
            }
            let effect = effect_tip(m, self.actor, idea + ON_TAKEN, c"IDEA_TAKEN_EFFECT")?;
            if !effect.is_empty() {
                newline(&mut delayed);
                delayed.extend_from_slice(effect.as_bytes());
            }
            let delayed = text(delayed)?;
            let buy = next.then(|| Offer {
                confirm,
                enabled: allowed,
                tooltip: tooltip.clone(),
                delayed: delayed.clone(),
                command: Command::Buy { index: id, kind, special },
            });
            items.push(Idea { texture: texture(m, idea, 0)?, index: id, name, tooltip, delayed, buy });
        }
        let bonus = description(m, g.handle.addr() + BONUS)?;
        let traditions = description(m, g.handle.addr() + TRADITIONS)?;
        let bonus_tip = match mode {
            Mode::National(_) => Tip::default(),
            Mode::Choice => {
                Tip::from(text([loc(m, "CV_IDEAS_BONUS_IDEA")?.as_bytes(), b"\n", modifier_lines(m, at + BONUS, false)?.as_bytes(), &reason].concat())?)
            }
            Mode::Taken(n) if n < items.len() => {
                Tip::new(lines(&[&loc(m, "CV_IDEAS_BONUS_IDEA_NOTUNLOCKED")?, &modifier_lines(m, at + BONUS, false)?])?, policies)
            }
            Mode::Taken(_) => Tip::from(modifier_lines(m, at + BONUS, false)?),
        };
        let action = match mode {
            Mode::National(_) => None,
            Mode::Taken(n) => {
                let (tip, confirm) = self.abandon(g, &name, n, kind)?;
                Some(Offer {
                    confirm: Some(confirm),
                    enabled: true,
                    tooltip: tip.main,
                    delayed: tip.delayed,
                    command: Command::Choose { index, abandon: true },
                })
            }
            Mode::Choice => {
                let enabled = self.free && limited as u8 == 0;
                let confirm = if enabled {
                    let title = format_text(m, c"CV_UNLOCK_IDEAGROUP_DIALOG_TITLE", &[(c"NAME", name.as_bytes())])?;
                    let mut body = format_text(m, c"CV_UNLOCK_IDEAGROUP_DIALOG_DESC", &[(c"NAME", name.as_bytes())])?.into_bytes();
                    body.push(b'\n');
                    Some(ConfirmPrompt { title, body: text(body)? })
                } else {
                    None
                };
                Some(Offer {
                    confirm,
                    enabled,
                    tooltip: category_tip.main.clone(),
                    delayed: category_tip.delayed.clone(),
                    command: Command::Choose { index, abandon: false },
                })
            }
        };
        let sprite = text(format!("GFX_idea_{}", g.key))?;
        let bonus_icon = texture(m, g.handle.addr() + BONUS, 0)?;
        let tradition_icons = if matches!(mode, Mode::National(_)) {
            [texture(m, g.handle.addr() + TRADITIONS, 0)?, texture(m, g.handle.addr() + TRADITIONS, 1)?]
        } else {
            [GameText::empty(), GameText::empty()]
        };
        let power_icon = text(match kind {
            PowerKind::Adm => "GFX_icon_powers_administrative",
            PowerKind::Dip => "GFX_icon_powers_diplomatic",
            PowerKind::Mil => "GFX_icon_powers_military",
        })?;
        let count = text(format!("{unlocked}/{}", items.len()))?;
        Ok(Group {
            progress,
            progress_tip,
            category_tip,
            bonus_tip,
            count,
            power_icon,
            sprite,
            bonus_icon,
            tradition_icons,
            index,
            name,
            kind,
            unlocked,
            ideas: items,
            cost,
            bonus,
            traditions,
            action,
        })
    }
}

fn trim_tooltip_whitespace(bytes: &[u8]) -> &[u8] {
    const TRIM: &[u8] = b"\n\t\r ";
    let start = bytes.iter().position(|b| !TRIM.contains(b)).unwrap_or(bytes.len());
    let end = bytes[start..].iter().rposition(|b| !TRIM.contains(b)).map_or(start, |i| start + i + 1);
    &bytes[start..end]
}

fn progress(purchased: usize, per_idea: usize, count: usize) -> i32 {
    let required = per_idea.saturating_mul(count);
    if required == 0 {
        return 0;
    }
    (purchased.min(required) * 100).div_ceil(required) as i32
}

fn ideas_to_unlock(purchased: usize, per_idea: usize) -> usize {
    per_idea - purchased.checked_rem(per_idea).unwrap_or(0)
}

pub(super) fn capture(m: &Memory, ctx: &World, c: Country, actor: Tag, picker: bool) -> GResult<Ideas> {
    let taken = ideas::taken(m, c)?;
    let definitions = ideas::groups(m)?;
    let indices =
        containers::pointers(m, ideas::database(m)? + ideas::IDEAS, containers::MOST)?.into_iter().enumerate().map(|(id, at)| (at, id as u32)).collect();
    let read = Capture { m, ctx, country: c, actor, indices, free: ideas::SLOT_FREE.call(m, [c.addr()])? & 255 != 0 };
    let mut national = None;
    let mut groups = Vec::new();
    let mut choices = Vec::new();
    let override_entry = m.ptr(c.addr() + NATIONAL)?;
    let mut purchased = 0;
    let lookup = |h: IdeaGroup| definitions.iter().find(|d| d.handle == h);
    if override_entry != 0 {
        if let Some(g) = IdeaGroup::from_addr(m.ptr(override_entry)?).and_then(lookup) {
            national = Some((g, m.i32(override_entry + Country::IDEA_GROUP_COUNT)?.max(0) as usize));
        }
    }
    for &(handle, n) in &taken {
        let Some(g) = handle.and_then(lookup) else { continue };
        if g.handle.free(m)? {
            if national.is_none() {
                national = Some((g, n as usize));
            }
        } else {
            purchased += n as usize;
            groups.push(read.group(g, Mode::Taken(n as usize))?);
        }
    }
    if picker {
        for g in &definitions {
            let at = g.handle.addr();
            if g.category < 3
                && m.call(m.vslot(at, GROUP_VISIBLE)?, &[at])? as u8 != 0
                && !g.handle.free(m)?
                && ideas::GROUP_ALLOWED.call(m, [at, actor.0 as usize])? as u8 != 0
                && !taken.iter().any(|(h, _)| *h == Some(g.handle))
            {
                choices.push(read.group(g, Mode::Choice)?)
            }
        }
    }
    let tech = c.technology(m)?.ok_or_else(|| "missing technology".to_string())?;
    let capacity = m.i32(tech.addr() + SLOTS)?.clamp(0, 4096) as usize;
    let mut slots = Vec::new();
    for category in technology::categories(m, c)? {
        if category.kind != PowerKind::Adm {
            continue;
        }
        let levels = m.ptr(category.address + technology::CATEGORY_LEVELS)?;
        for i in 0..=category.last {
            let level = m.ptr(levels + i as usize * 8)?;
            if level == 0 {
                continue;
            }
            let allowed = m.i32(level + SLOTS)?.max(0) as usize;
            if allowed <= slots.len() {
                continue;
            }
            if allowed > 4096 {
                return Err("too many idea group slots".to_string().into());
            }
            let name = research::name(m, level)?;
            while slots.len() < allowed {
                let available = slots.len() < capacity && read.free;
                let label =
                    if available { loc(m, "CV_IDEAS_GROUP_UNLOCK")? } else { format_text(m, c"CV_IDEAS_UNLOCK_ADM_LEVEL", &[(c"NAME", name.as_bytes())])? };
                let tooltip = if available {
                    format_text(m, c"CV_IDEAS_GROUP_UNLOCK_UNLOCKED", &[(c"NAME", name.as_bytes())])?
                } else {
                    localized(m, c"CV_IDEAS_UNLOCK_ADM_LEVEL_DESC", [(c"LEVEL", Integer(category.level)), (c"NEEDED", Integer(i))])?
                };
                let header = if available { tooltip.clone() } else { format_text(m, c"CV_IDEAS_GROUP_UNLOCK_LOCKED", &[(c"NAME", name.as_bytes())])? };
                slots.push(Slot { available, label, tooltip, header });
            }
        }
    }
    while slots.len() < capacity {
        let label = loc(m, "CV_IDEAS_GROUP_UNLOCK")?;
        let header = format_text(m, c"CV_IDEAS_GROUP_UNLOCK_UNLOCKED", &[(c"NAME", b"")])?;
        slots.push(Slot { available: read.free, tooltip: header.clone(), label, header });
    }
    let per_idea = m.i32(m.at(PER_IDEA))?.max(0) as usize;
    let mut progress_tip = GameText::empty();
    let mut unique = Tip::default();
    let national = if let Some((g, n)) = national {
        let group = read.group(g, Mode::National(n))?;
        unique = national_tip(m, g.handle.addr(), &group)?;
        progress_tip = if n < group.ideas.len() {
            let left = ideas_to_unlock(purchased, per_idea);
            format_text(m, c"CV_IDEAS_PROGRESS", &[(c"NUM_IDEAS", left.to_string().as_bytes())])?
        } else {
            format_text(m, c"CV_IDEAS_ALL_UNLOCKED", &[(c"NAME", modifier_name(m, g.handle.addr() + BONUS)?.as_bytes())])?
        };
        Some(group)
    } else {
        None
    };
    let progress = progress(purchased, per_idea, national.as_ref().map_or(0, |g| g.ideas.len()));
    Ok(Ideas { national, groups, choices, slots, progress, progress_tip, national_tip: unique })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn religious_reform_dialog_uses_the_current_faith_key_and_reform_name() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn lookup(out: *mut u8, key: *const std::ffi::c_char, args: usize, count: usize) {
            let result: &[u8] = if count == 1 && unsafe { CStr::from_ptr(*(args as *const *const std::ffi::c_char)) } == c"NAME" {
                match unsafe { CStr::from_ptr(key) }.to_bytes() {
                    b"CV_UNLOCK_IDEA_DIALOG_TITLE" => b"T",
                    b"faith_prompt" => unsafe { game_string::text((args + game_string::VALUE_TEXT) as *const u8) },
                    _ => b"",
                }
            } else {
                b""
            };
            unsafe { game_string::set_inline(out, result) };
        }
        extern "C" fn unused(_: usize) {}
        extern "C" fn enabled() -> u8 {
            1
        }
        let image = Image::new();
        image
            .function(RELIGIOUS_REFORMS.target().rva(), enabled as *const ())
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ());
        let faith = Object::new(REFORM_KEY + game_string::OBJECT).string(REFORM_KEY, "faith_prompt");
        let object = Object::new(Country::STATE_RELIGION + 8).points_to(Country::STATE_RELIGION, faith);
        let name = text(b"\xa7Yabc\xa7!").unwrap();
        let prompt = religious_idea_prompt(image.memory(), Country::from_addr(object.at()).unwrap(), &name).unwrap();
        assert_eq!(prompt.title.as_bytes(), b"T");
        assert_eq!(prompt.body, name);
    }

    #[test]
    fn national_ideas_count_down_to_the_next_unlock() {
        assert_eq!(ideas_to_unlock(0, 3), 3);
        assert_eq!(ideas_to_unlock(5, 3), 1);
        assert_eq!(ideas_to_unlock(6, 3), 3);
        assert_eq!(ideas_to_unlock(0, 0), 0);
    }

    #[test]
    fn idea_rows_preserve_their_own_color_and_line_endings() {
        let name = text("The Navigation Acts").unwrap();
        let modifiers = text(b"Trade Efficiency: \xa7G+10.0%\xa7!").unwrap();
        let expected = b"\xa7YThe Navigation Acts\xa7!\nDescription\nTrade Efficiency: \xa7G+10.0%\xa7!";
        for desc in [b"Description".as_slice(), b"Description\n"] {
            assert_eq!(idea_main(&name, desc, &modifiers, false).unwrap().as_bytes(), expected);
        }
        assert_eq!(idea_main(&name, b"", &modifiers, true).unwrap().as_bytes(), b"\xa7YThe Navigation Acts\xa7W\n\nTrade Efficiency: \xa7G+10.0%\xa7!");
    }
}
