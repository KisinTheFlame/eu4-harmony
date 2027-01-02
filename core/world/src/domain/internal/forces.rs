use super::naval_doctrines as navy;
use super::*;
pub(super) mod overview;
pub(super) mod stats;
use eu4_harmony_core_native::points::GameFunction;
const FREE_EXPLORATION: i32 = 0xdd;
const MONARCH: usize = 0x78;
const LAND_POOL: GameFunction<2> = GameFunction::at(0x3841b0);
const NAVAL_POOL: GameFunction<2> = GameFunction::at(0x384450);
pub(super) const MAINTENANCE: GameFunction<3> = GameFunction::at(0x3846f0);
const SLACKEN: GameFunction<3> = GameFunction::at(0x407ef0);
const SLACKENING: usize = 0x10a8;
const SLACKEN_TOKEN: u32 = 0x378e;
const DISCIPLINE: GameFunction<3> = GameFunction::at(0x341820);
const TACTICS: GameFunction<3> = GameFunction::at(0x3c74a0);
const CAPACITY: GameFunction<4> = GameFunction::at(0x347b60);
const WIDTH: usize = 0x233e418;
const TECHNOLOGY_WIDTH: usize = 0x60;
const LAND: usize = 0x9874;
const NAVAL: usize = 0x987c;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0xfb2274, "81 3c c1 dd 00 00 00", "Free leaders on exploration missions").uses(&[FREE_EXPLORATION as usize]),
        Point::keep(0xfb22df, "48 8b 4f 58", "Unit led by an explorer or conquistador").uses(&[eu4_harmony_core_native::objects::Leader::UNIT]),
        Point::keep(0xfb22e8, "48 8b 89 f8 01 00 00", "Leader mission").uses(&[eu4_harmony_core_native::objects::Unit::TASK]),
        Point::keep(0xfb22f7, "ff 50 50 83 f8 05 74 08 83 c0 f5 83 f8 01 77 19", "Exploration tasks"),
        Point::keep(0xfb2843, "48 8d 15 3e 1c c9 00", "Leader mission suffix prefix"),
        Point::keep(0xfb2882, "48 8d 15 8b 85 c8 00", "End leader mission suffix"),
        Point::keep(LAND_POOL, "40 55 53 56 57 41 56 41 57 48 8b ec 48 83 ec 78", "Land leaders without upkeep"),
        Point::keep(NAVAL_POOL, "40 55 53 56 57 41 56 41 57 48 8b ec 48 83 ec 78", "Naval leaders without upkeep"),
        Point::keep(MAINTENANCE, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54", "Format leader upkeep and recruitment cost"),
        Point::keep(0x384783, "44 39 7a 78 75 24 44 39 7a 7c 75 1e 8b 4a 40", "Exclude monarchs from both leader pools").uses(&[MONARCH]),
        Point::keep(SLACKEN, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Check recruitment standards"),
        Point::keep(0xfb1b44, "41 80 be a8 10 00 00 00", "Slacken recruitment standards frame").uses(&[SLACKENING]),
        Point::keep(
            0xfbbd98,
            "c7 40 44 8e 37 00 00 48 c7 40 48 ff ff 00 00 48 89 48 50 48 8d 05 06 cb c7 00 48 89 03",
            "Slacken recruitment standards command",
        )
        .uses(&[SLACKEN_TOKEN as usize]),
        Point::keep(0xfbbb0c, "48 8d 05 5d 1a cd 00 48 89 03 48 89 4b 50 88 53 58", "Military page order for all forts"),
        Point::keep(DISCIPLINE, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57", "Army discipline"),
        Point::keep(TACTICS, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Military tactics"),
        Point::keep(CAPACITY, "48 89 5c 24 18 48 89 4c 24 08 55 56 57", "Land force limit"),
        Point::keep(0xfb0bbf, "8b 15 53 d8 38 01 49 8b 8e 40 24 00 00 03 51 60 b9 d0 07 00 00 3b d1 0f 4f ca", "Combat width from technology and base")
            .uses(&[WIDTH, crate::Country::TECHNOLOGY, TECHNOLOGY_WIDTH]),
        Point::keep(0xfb101b, "41 8b 9e 74 98 00 00", "Land morale").uses(&[LAND]),
        Point::keep(0xfb144c, "41 8b 9e 7c 98 00 00", "Naval morale").uses(&[NAVAL]),
    ];
    points.extend(overview::points());
    points.extend(stats::points());
    points
}

pub(super) fn fort_order(tag: Tag, mothball: bool) -> String {
    use crate::commands::{write, Block};
    let fields = Block::new().tag("tag", tag.letters());
    write("mothball_all", if mothball { fields.word("mothball", "yes") } else { fields })
}

pub(super) fn capture(m: &Memory, ctx: &Ctx) -> GResult<Military> {
    let c = ctx.country;
    let tag = ctx.player.letters();
    let mut counts = [stats::Count::default(); 2];
    let free = crate::modifiers::value(m, crate::modifiers::values(m, c.addr())?, FREE_EXPLORATION)? != 0;
    let royals = leaders::Royals::read(m, c)?;
    let leaders = leaders::handles(m, ctx)?
        .into_iter()
        .map(|l| {
            let kind = l.kind(m)?;
            let count = &mut counts[usize::from(!matches!(kind, 0 | 2))];
            if free
                && matches!(kind, 2 | 3)
                && matches!(l.unit(m)?.map(|unit| crate::commands::movement::task_kind(m, unit)).transpose()?.flatten(), Some(5 | 11 | 12))
            {
                count.on_mission += 1;
            }
            if m.u64(l.addr() + MONARCH)? == 0 {
                count.total += 1;
            }
            leaders::row(m, tag, l, &royals)
        })
        .collect::<GResult<Box<[_]>>>()?;
    let technology = m.ptr(c.addr() + crate::Country::TECHNOLOGY)?;
    if technology == 0 {
        return Err("missing military technology".to_owned().into());
    }
    let width = m.i32(m.at(WIDTH))?.saturating_add(m.i32(technology + TECHNOLOGY_WIDTH)?);
    let mut army = 0i32;
    CAPACITY.call(m, [c.addr(), std::ptr::from_mut(&mut army) as usize, crate::modifiers::values(m, c.addr())?, 0])?;
    let ships = navy::written(m, navy::FORCE_LIMIT, c.addr(), 0)?;
    let slackening = m.u8(c.addr() + SLACKENING)? != 0;
    let (can, why) = game_string::written(m, |out| SLACKEN.call(m, [c.addr(), usize::from(!slackening), out]))?;
    let token = crate::commands::type_name(m, SLACKEN_TOKEN).ok_or_else(|| "unknown recruitment standards command".to_owned())?;
    let slacken_enabled = can as u8 != 0;
    let slacken_detail = text(why)?;
    let mut slacken = Choice::new(localized(m, "SLACKENRECRUITSTANDS")?, slacken_detail.clone(), slacken_enabled.then(|| piety::text(&token, ctx.player)))?;
    if slacken_enabled {
        slacken = slacken.confirmed_country_message(localized(m, "CONFIRM_SLACKEN")?, slacken_detail);
    }
    let professionalism = c.army_professionalism(m)?;
    let discipline = navy::written(m, DISCIPLINE, c.addr(), 0)?;
    let mut tactics = 0i32;
    let (_, sources) = game_string::written(m, |out| TACTICS.call(m, [c.addr(), &raw mut tactics as usize, out]))?;
    let adjusted = (i64::from(discipline) * i64::from(tactics) / 1000) as i32;
    let has_drilling = forts::drilling(m)?;
    Ok(Military {
        has_drilling,
        unit_headers: [
            Tip::new(localized(m, "FIRE")?, localized(m, "FIREDESCR")?),
            Tip::new(localized(m, "SHOCK")?, localized(m, "SHOCKDESCR")?),
            Tip::new(localized(m, "MORALE")?, localized(m, "MORALEDESCR")?),
            Tip::from(localized(m, "TECHNOLOGY")?),
        ],
        royal: recruitment::generals::royal(m, ctx)?,
        available: recruitment::choices(m, ctx, technology)?,
        slacken,
        slackening,
        forts: forts::capture(m, ctx, has_drilling)?,
        professionalism_frame: (professionalism.saturating_mul(100) / crate::Country::ARMY_PROFESSIONALISM_ONE).clamp(0, 100) as i32,
        overview: overview::capture(m, ctx, technology)?,
        land_morale: stats::morale_label(m, m.i32(c.addr() + LAND)?)?,
        naval_morale: stats::morale_label(m, m.i32(c.addr() + NAVAL)?)?,
        army_tradition: stats::tradition_label(m, c.army_tradition(m)?)?,
        navy_tradition: stats::tradition_label(m, c.navy_tradition(m)?)?,
        army_limit: stats::support(m, c.addr(), true, army)?,
        navy_limit: stats::support(m, c.addr(), false, ships)?,
        width: stats::yellow(m, width.max(2000))?,
        discipline: stats::discipline_label(m, discipline)?,
        tactics: stats::tactics_label(m, adjusted)?,
        defense: stats::signed_percent(m, modifier(m, ctx, "defensiveness")?)?,
        siege: stats::signed_percent(m, modifier(m, ctx, "siege_ability")?)?,
        stats: stats::capture(m, c.addr(), professionalism, discipline, adjusted, &sources)?,
        upkeep: [
            stats::pool(m, c.addr(), counts[0], LAND_POOL, c"ARMY_LEADER_LABEL", c"ARMY_UPKEEP_MOD_DESC")?,
            stats::pool(m, c.addr(), counts[1], NAVAL_POOL, c"NAVY_LEADER_LABEL", c"NAVY_UPKEEP_MOD_DESC")?,
        ],
        recruit: recruitment::generals::recruit(m, ctx)?,
        leaders,
        leader_headers: leaders::headers(m)?,
        doctrines: navy::chooser(m, ctx, navy::whole(ships))?,
    })
}
