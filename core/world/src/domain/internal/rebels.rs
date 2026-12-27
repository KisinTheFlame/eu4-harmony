//! The list entry stores the uprising tooltip separately. Its hover method
//! also changes map highlights, so only call the text producers here.
use super::*;
mod actions;
mod dialog;
mod orders;
use crate::{commands::movement::ArmyArray, conditions::Scope, domain::CheckedCall};
pub(super) use actions::action_bytes;
pub use actions::{Action, Kind};
use eu4_harmony_core_native::objects::{campaign::functions::COUNTRY_NAME, world::scope, RebelFaction, RebelFactionType, RouteOptions, World as NativeWorld};
pub use orders::Order;

static NAME: CheckedCall<2> = CheckedCall::direct(0xf80af8, "e8 43 ed b1 ff", "Rebel faction description");
static IDENTIFIER: CheckedCall<2> = CheckedCall::direct(0xf80b53, "e8 b8 df 54 00", "Rebel identifier in debug tooltips");
static TYPE_NAME: CheckedCall<2> = CheckedCall::direct(0xf80da5, "e8 a6 03 b1 ff", "Rebel type on the faction shield");
static DEMANDS: CheckedCall<3> = CheckedCall::direct(0xf80f99, "e8 92 d8 b1 ff", "Resolve a rebel faction's demands");
static UPRISING: CheckedCall<2> = CheckedCall::direct(0xf7dc9d, "e8 5e d8 b1 ff", "Both parts of the uprising progress tooltip");
static CHANGE: CheckedCall<2> = CheckedCall::direct(0xf8060e, "e8 4d 69 b2 ff", "Uprising progress direction");
static UNREST: CheckedCall<3> = CheckedCall::direct(0xf81529, "e8 02 29 a9 ff", "Unrest in a rebel province");
static ARMY: CheckedCall<7> = CheckedCall::direct(0xf813d3, "e8 48 3d b0 ff", "Size and composition of a rebel army");
static SOLDIERS: CheckedCall<3> = CheckedCall::direct(0xf8093f, "e8 2c 88 b6 ff", "Rebel army size label");

use eu4_harmony_core_native::{
    containers,
    objects::{army_rva, list, SubjectType},
};

// The view's predicate consults the current idler. Use the viewer and
// country list captured with this query for both ownership tests.
pub(super) fn visible(m: &Memory, ctx: &Ctx, f: RebelFaction, subjects: &[Tag]) -> GResult<bool> {
    let map = crate::province_array(m, ctx.world)?;
    let province = |id: i32| map.get(id as usize).ok_or_else(|| "invalid uprising province".to_owned());
    if !f.active_revolt(m)? {
        if f.progress(m)? > 0 || f.show_without_unrest(m)? {
            return Ok(true);
        }
        let owner = f.owner(m)?;
        if crate::country(m, ctx, owner)?.owned_count(m)? <= 0 {
            return Ok(false);
        }
        for id in f.provinces().read(m, 4096)? {
            let p = province(id)?;
            // Each province contributes max(unrest / 100, 0).
            if p.owner(m)?.index() == owner.index() && crate::domain::provinces::unrest(m, p)? / 100 > 0 {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    for node in containers::chain(m, m.ptr(f.armies_addr())?, list::NEXT, 4096)? {
        if !matches!(army_rva::FIND_ID.call(m, [node])?, 0 | 0x10) {
            return Ok(true);
        }
    }
    for id in f.occupied().read(m, containers::MOST)? {
        let owner = province(id)?.owner(m)?.index();
        if owner == ctx.player.index() || subjects.iter().any(|s| s.index() == owner) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf8d67b, "80 b9 8b 01 00 00 00", "Active revolt").uses(&[RebelFaction::ACTIVE_REVOLT]),
        Point::keep(0xf8d689, "e8 a2 9b b1 ff", "Check unrest for dormant factions"),
        Point::keep(0xf8d693, "41 83 be 48 01 00 00 00", "Revolt progress").uses(&[RebelFaction::PROGRESS]),
        Point::keep(0xf8d69d, "41 80 be 13 01 00 00 00", "Keep a faction without unrest").uses(&[RebelFaction::SHOW_WITHOUT_UNREST]),
        Point::keep(0xf8d6ce, "49 8b 9e e8 00 00 00", "Rebel army IDs").uses(&[RebelFaction::ARMIES]),
        Point::keep(0xf8d6e7, "e8 44 20 54 00", "Resolve rebel army IDs"),
        Point::keep(0xf8d738, "48 8b 43 10", "Next army ID").uses(&[list::NEXT]),
        Point::keep(0xf8d74c, "49 8b 9e 18 01 00 00 4d 8b 96 20 01 00 00", "Rebel occupations").uses(&[RebelFaction::OCCUPIED, RebelFaction::OCCUPIED + 8]),
        Point::keep(0xf8d8f8, "8b 42 14 39 41 14", "Order factions by number").uses(&[RebelFaction::ID + 4]),
        Point::keep(0xf8da88, "80 b8 57 01 00 00 00", "Show subject revolts").uses(&[SubjectType::SHOW_REVOLTS]),
        NAME.point(),
        IDENTIFIER.point(),
        TYPE_NAME.point(),
        DEMANDS.point(),
        UPRISING.point(),
        CHANGE.point(),
        UNREST.point(),
        ARMY.point(),
        SOLDIERS.point(),
        Point::keep(0xf80a87, "44 38 a8 86 01 00 00 75 06 4c 39 68 20 75 0d 80 b8 87 01 00 00 00", "Rebel faction still displayed by the list").uses(&[
            RebelFaction::DISBANDED,
            RebelFaction::TYPE,
            RebelFaction::PERSISTENT,
        ]),
        Point::keep(0xf80247, "48 8d 90 80 00 00 00", "Rebel faction display name").uses(&[RebelFaction::DISPLAY]),
        Point::keep(0xf80b35, "80 b8 a0 23 00 00 00", "Show debug information in tooltips").uses(&[NativeWorld::DEBUG_TOOLTIPS]),
        Point::keep(0xf8138f, "48 8b 4b 30", "Country facing the uprising").uses(&[RebelFaction::OWNER]),
        Point::keep(0xf80bfd, "4c 8b 40 38", "Country supported by the rebels").uses(&[RebelFaction::TARGET]),
        Point::keep(0xf81438, "48 8b b8 68 01 00 00", "Provinces supporting a faction").uses(&[RebelFaction::PROVINCES]),
        Point::keep(0xf80de4, "8b 88 80 01 00 00", "Rebel demands seed").uses(&[RebelFaction::SEED]),
        Point::keep(0xf80ee4, "48 8b 48 10 48 89 4d 6c", "Set the faction in the scope at rbp plus 0x20")
            .uses(&[RebelFaction::ID, scope::REBEL_FACTION + 0x20]),
        Point::keep(0xf80ef8, "48 81 c1 50 02 00 00", "Rebel demands effect").uses(&[RebelFactionType::DEMANDS]),
        Point::keep(0xf804a7, "49 81 c0 88 02 00 00", "Rebel goal name").uses(&[RebelFactionType::GOAL]),
        Point::keep(0xf80f8a, "49 81 c0 a8 02 00 00", "Rebel demands description").uses(&[RebelFactionType::DESCRIPTION]),
    ]
    .into_iter()
    .chain(dialog::points())
    .chain(actions::points())
    .chain(orders::points())
    .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub demand_lines: Box<[GameText]>,
    pub enforce_tip: Tip,
    pub siege: GameText,
    pub siege_frame: i32,
    pub siege_tip: Tip,
    pub army_description: GameText,
    pub owner: Tag,
    pub name: Tip,
    pub shield: Tip,
    pub target: Option<Tag>,
    pub image: i32,
    pub goal: GameText,
    pub demands: Tip,
    pub uprising: Tip,
    pub army: GameText,
    pub size: Tip,
    pub count: GameText,
    pub provinces: Tip,
    pub handle: Tip,
    pub subject: Tip,
}

impl Details {
    pub(super) fn bytes(&self) -> usize {
        self.goal.byte_len()
            + std::mem::size_of_val(&*self.demand_lines)
            + self.demand_lines.iter().map(GameText::byte_len).sum::<usize>()
            + self.enforce_tip.bytes()
            + self.siege.byte_len()
            + self.siege_tip.bytes()
            + self.army_description.byte_len()
            + self.army.byte_len()
            + self.count.byte_len()
            + [&self.name, &self.shield, &self.demands, &self.uprising, &self.size, &self.provinces, &self.handle, &self.subject]
                .into_iter()
                .map(Tip::bytes)
                .sum::<usize>()
    }
}

fn uprising(m: &Memory, f: RebelFaction) -> GResult<Tip> {
    let (main, delayed) = crate::domain::dialogs::hover::topbar::with_tooltip_aggregate(m, |out| UPRISING.target().call(m, [f.addr(), out]).map(|_| ()))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn provinces(m: &Memory, ctx: &Ctx, ids: &[i32]) -> GResult<Tip> {
    let map = crate::province_array(m, ctx.world)?;
    let mut lines = Vec::new();
    for &id in ids {
        let p = map.get(id as usize).ok_or_else(|| "invalid rebel province".to_owned())?;
        let unrest = crate::domain::provinces::unrest(m, p)?;
        let color = if unrest <= 0 {
            b'g'
        } else if unrest > 5000 {
            b'R'
        } else {
            b'Y'
        };
        let (_, value) = game_string::written(m, |out| UNREST.target().call(m, [out, &raw const unrest as usize, 0]))?;
        lines.extend(province_name(m, p)?.into_bytes());
        lines.extend([b':', b' ', 0xa7, color]);
        lines.extend(value);
        lines.extend(b"\xa7!\n");
        if lines.len() > crate::economy::MAX_GAME_TEXT_BYTES {
            return Err("rebel province list exceeds text capacity".to_owned().into());
        }
    }
    Ok(text(lines)?.into())
}

pub(super) fn row(m: &Memory, ctx: &Ctx, f: RebelFaction, provoke: bool, cores: &[expansion::Core]) -> GResult<Faction> {
    let kind = f.r#type(m)?.ok_or_else(|| "missing rebel type".to_owned())?;
    let id = f.id(m)?;
    let mut scope = actions::faction_scope(m, ctx.player, f)?;
    let effects = tooltip::effect_lines(m, kind.demands_addr(), scope.address())?;
    let resolve = |key| game_string::written(m, |out| DEMANDS.target().call(m, [f.addr(), out, key])).map(|(_, bytes)| bytes);
    let demands = Tip::new(text(resolve(kind.description().addr())?)?, trim(m, effects.as_bytes())?);
    let goal = dialog::goal(m, f, resolve(kind.goal().addr())?)?;
    let name = text(game_string::written(m, |out| NAME.target().call(m, [f.addr(), out]))?.1)?;
    let debug = if ctx.world.debug_tooltips(m)? {
        let (_, value) = game_string::written(m, |out| IDENTIFIER.target().call(m, [f.addr() + RebelFaction::ID, out]))?;
        text([b"ID: ".as_slice(), &value].concat())?
    } else {
        GameText::empty()
    };
    let target = f.target(m)?;
    let shield = if target.valid() {
        let country = game_string::read(m, COUNTRY_NAME.call(m, [&raw const target.0 as usize, 0, 0, 0])?)?;
        game_string::localized_with(m, c"REBELS_FIGHT_FOR".as_ptr() as usize, &[(c"NATION", &country)])?
    } else {
        game_string::written(m, |out| TYPE_NAME.target().call(m, [kind.addr(), out]))?.1
    };
    let ids = f.provinces().read(m, 4096)?;
    let targets = dialog::targets(m, ctx, f, &ids)?;
    let siege = dialog::siege(m, kind, f, targets.first().copied())?;
    let mut change = 0i32;
    CHANGE.target().call(m, [f.addr(), &raw mut change as usize])?;
    let color = if change > 0 { b'W' } else { b'g' };
    let percent = (f.progress(m)?.min(100_000) / 1000).to_string();
    let progress = text([&[0xa7, color][..], percent.as_bytes(), b"%\xa7!"].concat())?;
    let owner = crate::country(m, ctx, f.owner(m)?)?;
    let mut list = ArmyArray::new(m);
    let mut factor = 0i32;
    let (total, size) = game_string::written(m, |out| {
        game_string::localize_into(m, out, c"REBELS_ARMY_DUE_TO".as_ptr() as usize, 0, 0)?;
        ARMY.target()
            .call(m, [ctx.countries.addr(), owner.addr(), f.addr(), &raw mut list as usize, out, RouteOptions::NO_TAG as usize, &raw mut factor as usize])
    })?;
    let soldiers = (total as i32).wrapping_mul(1000);
    let army = text(game_string::written(m, |out| SOLDIERS.target().call(m, [out, &raw const soldiers as usize, &raw const soldiers as usize]))?.1)?;
    let actions = if f.owner(m)? == ctx.player { actions::capture(m, ctx, f, &targets, &demands.delayed, provoke, cores)? } else { Box::default() };
    let details = Details {
        demand_lines: dialog::split(&demands.delayed)?,
        enforce_tip: dialog::effect_tip(m, "CV_GOVREBELS_ENFORCEDEMANDS", &demands.delayed)?,
        siege_tip: dialog::effect_tip(m, "CV_GOVREBELS_ONSIEGEWON", &siege)?,
        siege_frame: if siege.is_empty() { 3 } else { 0 },
        siege: if siege.is_empty() { localized(m, "REB_NO_EFFECT")? } else { siege },
        army_description: dialog::army_description(m, f, &army)?,
        owner: f.owner(m)?,
        name: Tip::new(name, debug),
        target: target.valid().then_some(target),
        image: !kind.image(m)?,
        shield: text(shield)?.into(),
        demands,
        goal,
        uprising: uprising(m, f)?,
        count: number(ids.len())?,
        provinces: provinces(m, ctx, &ids)?,
        army,
        size: text(size)?.into(),
        handle: localized(m, "CV_REBEL_HANDLE_DESC")?.into(),
        subject: localized(m, "SUBJECT_REVOLT_DESC")?.into(),
    };
    Ok(Faction { id, name: text(f.display().read(m)?)?, progress, details, actions })
}
