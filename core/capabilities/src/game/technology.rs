//! Technology: the player's three technologies as the technology view shows
//! them, and researching the next level with its research button
//! (docs/game/countries/power-spending.md, "Technology").
use super::{
    action,
    power::{self, ADVANCE_TECH},
    Country, GResult, Session, Tag,
};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::gui::functions::ADD_MONTHS;
#[cfg(test)]
use eu4_harmony_core_native::objects::Technology;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::technology::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, PowerKind},
    technology::TechnologyOption,
};

use eu4_harmony_core_world::domain::development::technology::*;

// Shared dependency points are registered by the development domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

fn category(m: &Memory, country: Country, kind: PowerKind) -> GResult<Category> {
    categories(m, country)?.into_iter().find(|c| c.kind == kind).ok_or_else(|| format!("no {kind:?} technology").into())
}

/// Whether `player` can research the next level of `category` now, as the
/// view's button says: at the last level it cannot, in the framework's words,
/// as research refuses it; with too few points the reasons are the tooltip's
/// lines saying so and when it will have them.
fn choice(m: &Memory, player: Tag, country: Country, date: i32, category: &Category) -> GResult<Choice> {
    if category.level >= category.last {
        return Ok(Choice::cannot(vec![checks::last_level(key(category.kind)).message], Vec::new()));
    }
    let cost = power::cost(m, player, ADVANCE_TECH, category.kind, category.index)?;
    let price = vec![Amount::new(category.kind.resource(), cost as f64)];
    let have = power::points_of(m, country.addr(), category.kind)?;
    if cost <= have {
        return Ok(Choice::can(price));
    }
    let kind = eu4_harmony_core_native::game_text::to_utf8(&game_string::localized(m, power_name(category.kind).as_ptr() as usize)?);
    let values = [(c"TYPE", kind), (c"POWER_COST", power::whole(cost)), (c"POWER_AVAILABLE", power::whole(have))];
    let mut reasons = power::tooltip(m, c"CV_RESEARCH_TECH_NOPOWER", &values)?;
    reasons.extend(when(m, country, date, cost, category.kind)?);
    Ok(Choice::cannot(reasons, price))
}

/// The localisation key of a kind of power's name, as the technology view
/// writes it in its tooltip (`0xa491f0`).
fn power_name(kind: PowerKind) -> &'static std::ffi::CStr {
    match kind {
        PowerKind::Adm => c"MON_ADM_LONG",
        PowerKind::Dip => c"MON_DIP_LONG",
        PowerKind::Mil => c"MON_MIL_LONG",
    }
}

/// The technology view's line of when the country will have `cost` points
/// of `kind`: the date at its monthly gain, or that it gains none.
fn when(m: &Memory, country: Country, date: i32, cost: i32, kind: PowerKind) -> GResult<Vec<String>> {
    let thousandths = cost.saturating_mul(1000);
    let months = MONTHS_UNTIL.call(m, [country.addr(), &thousandths as *const i32 as usize, kind as usize])? as i32;
    if months <= 0 {
        return power::tooltip(m, c"RESEARCH_NEVER", &[]);
    }
    let mut day = date;
    ADD_MONTHS.call(m, [&mut day as *mut i32 as usize, months as usize])?;
    power::tooltip(m, c"RESEARCH_WHEN", &[(c"DATE", power::date_text(m, day)?)])
}

/// The player's technologies, administrative, diplomatic and military.
pub fn options(Session { m, ctx, .. }: Session) -> GResult<Vec<TechnologyOption>> {
    let found = categories(m, ctx.country)?;
    PowerKind::ALL
        .into_iter()
        .map(|kind| {
            let category = found.iter().find(|c| c.kind == kind).ok_or_else(|| format!("no {kind:?} technology"))?;
            Ok(TechnologyOption { technology: kind, level: category.level.max(0) as u32, choice: choice(m, ctx.player, ctx.country, ctx.date, category)? })
        })
        .collect()
}

/// Researches the next level of `technology`, as the view's research button
/// does: the game's spend_power command with the category's index.
pub fn research(Session { m, ctx, commands, .. }: Session, args::Research { technology }: args::Research) -> GResult<()> {
    let category = category(m, ctx.country, technology)?;
    if category.level >= category.last {
        return Err(checks::last_level(key(technology)));
    }
    action::allowed(&choice(m, ctx.player, ctx.country, ctx.date, &category)?, "research it")?;
    power::spend(commands, ctx.player, ADVANCE_TECH, technology, category.index, "research it")
}

/// A kind of power as its argument names it.
pub fn key(kind: PowerKind) -> &'static str {
    match kind {
        PowerKind::Adm => "adm",
        PowerKind::Dip => "dip",
        PowerKind::Mil => "mil",
    }
}

/// The refusals the framework words itself of research.
mod checks {
    use crate::game::{Fail, Status};

    /// The refusal of research in a technology at its last level, named by its
    /// kind (`adm`, `dip`, `mil`).
    pub fn last_level(technology: &str) -> Fail {
        Fail::new(Status::Rejected, format!("the {technology} technology is at its last level"))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_last_level_names_the_technology() {
            assert_eq!(super::last_level("dip").message, "the dip technology is at its last level");
        }
    }
}

crate::catalogue::bind! {
    eu4_harmony_remote::technology: TechnologyRequest => TechnologyAnswer;
    Options => options;
    Research => research;
}

#[cfg(test)]
mod tests {
    use crate::game::As;
    use super::*;
    use crate::game::{
        buffers::{self, Image, Object},
        commands::record,
        Caller, Fail, Status,
    };

    /// France at the last level of its administrative and diplomatic
    /// technologies, of three levels each, and with no military category;
    /// the categories' database a global of the game's. Runs `action` over
    /// its session.
    fn france<T>(action: impl FnOnce(Session) -> GResult<T>) -> GResult<T> {
        let image = Image::new();
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let category = |kind: i32, index: i32| Object::new(KIND + 8).i32(KIND, kind).i32(INDEX, index).vector(CATEGORY_LEVELS, &[1, 2, 3]);
        let (adm, dip) = (category(0, 0), category(1, 1));
        let database = Object::new(CATEGORY_LIST + 0x10).vector(CATEGORY_LIST, &[adm.at() as u64, dip.at() as u64]);
        image.u64(CATEGORIES, database.at() as u64);
        // The levels, two i32 a word: 2 and 2, each category's last.
        let technology = Object::new(Technology::LEVELS + 0x10).vector(Technology::LEVELS, &[2 | 2 << 32]);
        let country = Object::country(fra, Country::TECHNOLOGY + 8).points_to(Country::TECHNOLOGY, technology);
        let countries = Object::countries(&[&country]);
        let result = action(buffers::session(image.memory(), 0, fra, country.at(), countries.at(), Caller::Remote(As::Player)));
        drop((adm, dip, database, country, countries, image));
        result
    }

    fn refused<T>(result: GResult<T>) -> (Status, String) {
        let Err(Fail { status, message }) = result else { panic!("the action was carried out") };
        (status, message)
    }

    #[test]
    fn a_technology_at_its_last_level_is_not_researched_and_one_not_kept_is_not_found() {
        let research = |technology| refused(france(|s| research(s, args::Research { technology })));
        assert_eq!(research(PowerKind::Adm), (Status::Rejected, "the adm technology is at its last level".into()));
        assert_eq!(research(PowerKind::Dip), (Status::Rejected, "the dip technology is at its last level".into()));
        assert_eq!(research(PowerKind::Mil).1, "no Mil technology");
        assert!(record::posted().is_empty());
    }

    #[test]
    fn the_options_need_every_kind_of_technology() {
        assert_eq!(refused(france(options)).1, "no Mil technology");
    }
}
