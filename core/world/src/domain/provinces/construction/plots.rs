//! Only game data crosses into the building panel. The layout and the
//! choice among available sprites belong to the interface.
use super::*;
use crate::{
    commands::movement::{ArmyArray as PointerArray, SETTING},
    domain::{development::technology, governance::RIGHTS, internal::missionaries::PROGRESS_SEPARATOR, CheckedCall},
    economy::{
        localized,
        Value::{Integer, Text},
    },
    Country,
};
use eu4_harmony_core_native::{
    layout::PtrCArray,
    objects::{PtrVec, Religion},
    points::GameFunction,
};

const MAX_PLOTS: usize = 0x233f23c;
const TRADE_SPACE: usize = 0x233f258;
const DEFINITIONS: usize = 0x10;
const EXTRA_PLOTS: usize = 0xcb;
const LIMIT: usize = 4096;

static ACTIVE: CheckedCall<1> = CheckedCall::direct(0x138f3f7, "e8 a4 c0 68 ff", "Active building construction");
static POTENTIAL: CheckedCall<2> = CheckedCall::direct(0x138ff4d, "e8 ce 30 67 ff", "Potential province plots");
static REQUIRED: CheckedCall<1> = CheckedCall::direct(0x138b800, "e8 4b 7a 67 ff", "Development needed for another building");
static FREE: CheckedCall<1> = CheckedCall::direct(0x138ae96, "e8 55 86 67 ff", "Currently unused plots");
static POSSIBLE: CheckedCall<5> = CheckedCall::direct(0x138af03, "e8 98 86 67 ff", "Buildings available to the player in this province");
static DESCRIBE: CheckedCall<5> = CheckedCall::direct(0x138bac5, "e8 46 e0 e5 fe", "Building description and delayed effects");
static BUSY: CheckedCall<2> = CheckedCall::direct(0x138baee, "e8 fd ff 68 ff", "Mutually exclusive construction");
static CANCEL: CheckedCall<4> = CheckedCall::direct(0x138bec1, "e8 7a f6 68 ff", "Reasons a building cannot be canceled");
static MANUFACTORY: CheckedCall<2> = CheckedCall::direct(0x1328726, "e8 e5 52 ec fe", "Manufactory for the selected province trade good");
static BUILDINGS: CheckedCall<0> = CheckedCall::direct(0x1388fba, "e8 d1 c3 e5 fe", "Province buildings");
static CAN_BUILD: CheckedCall<7> = CheckedCall::direct(0x1389084, "e8 27 1c fa fe", "Province building requirements");
static PRICE: CheckedCall<4> = CheckedCall::direct(0x138909b, "e8 80 13 fa fe", "Province building price");
const CAN_DESTROY: GameFunction<3> = GameFunction::at(0x32b460);

pub(super) fn points() -> Vec<Point> {
    vec![
        ACTIVE.point(),
        POTENTIAL.point(),
        REQUIRED.point(),
        FREE.point(),
        POSSIBLE.point(),
        DESCRIBE.point(),
        BUSY.point(),
        CANCEL.point(),
        MANUFACTORY.point(),
        BUILDINGS.point(),
        CAN_BUILD.point(),
        PRICE.point(),
        Point::keep(CAN_DESTROY, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 4d 8b c8", "Building destruction requirements"),
        Point::keep(0x1388fc2, "48 8b 40 10", "Building list").uses(&[DEFINITIONS]),
        Point::keep(0x138ef82, "44 8b 05 b3 02 fb 00 41 8b c0 2b 05 c6 02 fb 00", "Plot limit and space for a center of trade").uses(&[MAX_PLOTS, TRADE_SPACE]),
        Point::keep(0x138f7fe, "49 8d 55 48", "Building subwindow name").uses(&[Building::DEFAULT_NAME]),
        Point::keep(0x138bc16, "4c 8b 59 18", "Next building in an upgrade chain").uses(&[Building::UPGRADE]),
        Point::keep(0x138af50, "81 38 cb 00 00 00", "Building grants additional plots").uses(&[EXTRA_PLOTS]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plot {
    pub key: GameText,
    pub sprites: Vec<GameText>,
    pub kind: PlotKind,
    pub tip: Tip,
}

impl Plot {
    pub(in crate::domain::provinces) fn bytes(&self) -> usize {
        self.key.byte_len() + self.tip.bytes() + self.sprites.capacity() * size_of::<GameText>() + self.sprites.iter().map(GameText::byte_len).sum::<usize>()
    }

    fn vacant(kind: PlotKind, tip: Tip) -> Self {
        Self { key: GameText::empty(), sprites: vec![], kind, tip }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotKind {
    Constructing { percent: u8, cancel: Option<Action> },
    Built { upgrade: Option<Action>, destroy: Option<Action> },
    Empty,
    Locked { required: i32, available: bool },
}

fn sprites(m: &Memory, owner: Country, b: Building) -> GResult<Vec<GameText>> {
    let mut result = Vec::with_capacity(5);
    let key = b.name().read(m)?;
    let variant = |suffix: &[u8]| text([b"GFX_".as_slice(), &key, b"_", suffix].concat());
    if let Some(religion) = owner.state_religion(m)? {
        result.push(variant(&religion.key().read(m)?)?);
        let group = religion.group(m)?;
        if group != 0 {
            result.push(variant(&game_string::read(m, group + Religion::GROUP_KEY)?)?);
        }
    }
    let culture = owner.graphical_culture(m)?;
    if culture != 0 {
        result.push(variant(&game_string::read(m, culture + Country::GRAPHICS_KEY)?)?);
    }
    result.push(text([b"GFX_".as_slice(), &key].concat())?);
    result.push(text("GFX_building_default")?);
    Ok(result)
}

// A CArray of definition pointers has the same native storage and release
// method as the array of army pointers. Its fifth argument excludes foreign land.
fn possible(m: &Memory, p: Province, actor: Tag) -> GResult<Vec<Building>> {
    let mut array = PointerArray::new(m);
    let at = &raw mut array as usize;
    POSSIBLE.target().call(m, [p.addr(), actor.0 as usize, at, 0, 0])?;
    Ok(PtrCArray::<Building>::from_addr(at).unwrap().read(m, LIMIT)?)
}

fn buildable(m: &Memory, ctx: &Ctx, page: &Page) -> GResult<bool> {
    Ok(page.owner == page.actor
        || (!page.native_buildings && SETTING.call(m, [m.at(RIGHTS)])? as u8 != 0 && ctx.country.subjects().read(m, LIMIT)?.contains(&page.owner)))
}

fn cost(m: &Memory, country: Country, p: Province, b: Building) -> GResult<i32> {
    let mut price = 0i32;
    PRICE.target().call(m, [country.addr(), &raw mut price as usize, b.addr(), p.addr()])?;
    Ok(price)
}

fn selector(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, choices: &[Building], definitions: &[Building], db: usize) -> GResult<()> {
    let manufactory = match p.trade_good(m)? {
        Some(good) => MANUFACTORY.target().call(m, [db, good.addr()])?,
        None => 0,
    };
    for b in definitions {
        let index = b.index(m)?;
        if index > 0 {
            page.slots.push(BuildingSlot { identity: index as u64, key: text(b.name().read(m)?)?, manufactory: manufactory == b.addr() });
        }
    }
    let country = ctx.country.addr();
    let treasury = ctx.country.treasury(m)?;
    for &b in choices {
        let index = b.index(m)?;
        let price = cost(m, ctx.country, p, b)?;
        let enabled = price <= treasury && CAN_BUILD.target().call(m, [country, b.addr(), p.addr(), 0, 0, 0, 0])? as u8 != 0;
        let build = Action::Build(index);
        let written = if enabled { details::building_order(build, page.actor, page.province.get()) } else { None };
        let tag = if page.native_buildings { page.owner } else { page.actor };
        let tip = tooltip(m, |out| DESCRIBE.target().call(m, [b.addr(), out, tag.0 as usize, usize::from(page.native_buildings), p.addr()]))?;
        page.offer(build, tip, written, None)?;
        page.rows.push(Row {
            identity: index as u64,
            name: text(prompts::building_name(m, b, p)?)?,
            amount: text(format!("{:.2}", crate::thousandths(price)))?,
            progress: 0,
            choice: Some(build),
        });
    }
    Ok(())
}

fn upgrade(m: &Memory, b: Building, choices: &[Building]) -> GResult<Option<Building>> {
    let mut best = None;
    let mut next = b.upgrade(m)?;
    for _ in 0..choices.len() {
        let Some(candidate) = next.filter(|next| choices.contains(next)) else { break };
        best = Some(candidate);
        next = candidate.upgrade(m)?;
    }
    Ok(best)
}

fn tech_tip(m: &Memory, owner: Country, p: Province, next: Building, delayed: &mut Vec<u8>) -> GResult<()> {
    let index = next.index(m)?;
    if !(1..LIMIT as i32).contains(&index) {
        return Ok(());
    }
    for category in technology::categories(m, owner)? {
        if let Some(level) = category.building_level(m, index as usize)? {
            let message = localized(
                m,
                c"CANT_UPGRADE_UNTIL_TECH",
                [(c"TECH", Text(&category.display_name(m)?)), (c"LEVEL", Integer(level)), (c"NAME", Text(&prompts::building_name(m, next, p)?))],
            )?;
            delayed.extend_from_slice(b"\n\xa7Y");
            delayed.extend_from_slice(message.as_bytes());
            delayed.extend_from_slice(b"\xa7!");
            break;
        }
    }
    Ok(())
}

fn building_tip(m: &Memory, page: &Page, owner: Country, p: Province, b: Building, needs_tech: bool) -> GResult<Tip> {
    // The first call fills both strings. Cancellation appends to the main
    // string only. The busy check takes a separate, single string.
    let mut tip = tooltip(m, |out| {
        DESCRIBE.target().call(m, [b.addr(), out, page.owner.0 as usize, 1, p.addr()])?;
        CANCEL.target().call(m, [p.addr(), b.addr(), page.actor.0 as usize, out])
    })?;
    let (busy, reason) = game_string::written(m, |out| BUSY.target().call(m, [p.addr(), out]))?;
    let mut delayed = tip.delayed.as_bytes().to_vec();
    if busy as u8 != 0 {
        delayed.extend(game_string::read(m, m.at(PROGRESS_SEPARATOR))?);
        delayed.extend(reason);
    } else if needs_tech {
        if let Some(next) = b.upgrade(m)? {
            tech_tip(m, owner, p, next, &mut delayed)?;
        }
    }
    tip.delayed = text(delayed)?;
    Ok(tip)
}

fn destroy(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, b: Building, active: Option<Building>) -> GResult<Option<Action>> {
    if CAN_DESTROY.call(m, [ctx.country.addr(), b.addr(), p.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let siege = p.active_siege(m)? != 0;
    let command = Action::Destroy(b.index(m)?);
    let province = Text(details::province_name(page));
    let tip = if siege {
        localized(m, c"MACRO_UNDER_SIEGE", [(c"PROVINCE", province)])?
    } else if let Some(building) = active {
        localized(m, c"MACRO_ARE_BUILDING", [(c"BUILDING", Text(&prompts::building_name(m, building, p)?)), (c"PROVINCE", province)])?
    } else {
        localized(m, c"DESTROY_BUILDING", [(c"BUILDING", Text(&prompts::building_name(m, b, p)?))])?
    };
    let enabled = !siege && active.is_none();
    let written = if enabled { details::building_order(command, page.actor, page.province.get()) } else { None };
    let prompt = if enabled { Some(prompts::destroy(m, p, page, b)?) } else { None };
    page.offer(command, tip.into(), written, prompt)?;
    Ok(Some(command))
}

fn empty_tip(m: &Memory, p: Province, permitted: bool, controlled: bool, any: bool) -> GResult<Tip> {
    if !permitted {
        return Ok(details::name(m, "EMPTY_BUILDING_SLOT_OTHER")?.into());
    }
    if !controlled {
        return Ok(details::name(m, "CANT_BUILD_IN_OCCUPIED")?.into());
    }
    let (busy, why) = game_string::written(m, |out| BUSY.target().call(m, [p.addr(), out]))?;
    if busy as u8 != 0 {
        return Ok(text(why)?.into());
    }
    if any {
        Ok(details::name(m, "EMPTY_BUILDING_SLOT")?.into())
    } else {
        Ok(Tip::new(details::name(m, "NO_POSSIBLE_BUILDINGS")?, details::name(m, "NO_POSSIBLE_BUILDINGS_DESC")?))
    }
}

fn locked_available(m: &Memory, p: Province, choices: &[Building]) -> GResult<bool> {
    if FREE.target().call(m, [p.addr()])? as i32 == 0 {
        for b in choices {
            if crate::modifiers::value(m, b.modifiers().addr(), EXTRA_PLOTS as i32)? >= 1000 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn vacant_count(used: usize, limit: usize, allowed: i32, potential: i32) -> (usize, bool) {
    let empty = limit.min(allowed.max(0) as usize).saturating_sub(used);
    (empty, allowed < potential && used + empty < limit)
}

pub(in crate::domain::provinces) fn buildings(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if !page.owner.valid() {
        return Ok(());
    }
    let owner = crate::country(m, ctx, page.owner)?;
    page.native_buildings = values::native(m, owner)?;
    let permitted = buildable(m, ctx, page)?;
    let controlled = page.owner == page.controller;
    page.buildable = permitted && controlled;
    let db = BUILDINGS.target().call(m, [])?;
    if db == 0 {
        return Ok(());
    }
    let definitions = PtrVec::<Building>::from_addr(db + DEFINITIONS).unwrap().read(m, LIMIT)?;
    let choices = if page.buildable { possible(m, p, page.actor)? } else { vec![] };
    if page.buildable {
        selector(m, ctx, p, page, &choices, &definitions, db)?;
    }
    if page.native_buildings {
        return Ok(());
    }
    let native_actor = ctx.country.native(m)? != 0;
    let mismatch = if native_actor != (owner.native(m)? != 0) {
        Some(Tip::from(details::name(m, if native_actor { "BUILDING_SLOT_NATIVE_IN_NON_NATIVE" } else { "BUILDING_SLOT_NON_NATIVE_IN_NATIVE" })?))
    } else {
        None
    };
    page.empty_enabled = !choices.is_empty() && mismatch.is_none();
    let space = if p.center_of_trade(m)?.is_some() { m.i32(m.at(TRADE_SPACE))? } else { 0 };
    let limit = m.i32(m.at(MAX_PLOTS))?.saturating_sub(space).clamp(0, LIMIT as i32) as usize;
    let construction = Construction::from_addr(ACTIVE.target().call(m, [p.addr()])?);
    let active = construction.map(|c| c.makes(m)).transpose()?.and_then(Building::from_addr);
    let active = match active {
        Some(b) if b.index(m)? != 0 => Some(b),
        _ => None,
    };
    if let Some((c, b)) = construction.zip(active).filter(|_| limit != 0) {
        let raw = c.progress(m)?;
        let tip = match &mismatch {
            Some(tip) => tip.clone(),
            None => building_tip(m, page, owner, p, b, false)?,
        };
        let cancel = if c.builder(m)? == page.actor {
            let cancel = Action::Cancel(b.index(m)?, c.start(m)?);
            page.offer(cancel, tip.clone(), details::building_order(cancel, page.actor, page.province.get()), Some(prompts::cancel(m, p, page, b, raw)?))?;
            Some(cancel)
        } else {
            None
        };
        page.plots.push(Plot {
            key: text(b.default_name().read(m)?)?,
            sprites: sprites(m, owner, b)?,
            kind: PlotKind::Constructing { percent: percent(raw), cancel },
            tip,
        });
    }
    for b in definitions {
        if page.plots.len() >= limit {
            break;
        }
        let index = b.index(m)?;
        if index <= 0 {
            continue;
        }
        let Some(slot) = p.buildings().get(m, index as usize, LIMIT)? else { continue };
        let Some(definition) = slot.building(m)? else { continue };
        if definition.index(m)? == 0 {
            continue;
        }
        let next = upgrade(m, b, &choices)?;
        let tip = match &mismatch {
            Some(tip) => tip.clone(),
            None => building_tip(m, page, owner, p, b, controlled && next.is_none())?,
        };
        let upgrade = next
            .map(|next| next.index(m).map(Action::Build))
            .transpose()?
            .filter(|build| page.empty_enabled && active.is_none() && page.choices.iter().any(|choice| choice.action == *build && choice.command.is_some()));
        let destroy = destroy(m, ctx, p, page, b, active)?;
        page.plots.push(Plot { key: text(b.default_name().read(m)?)?, sprites: sprites(m, owner, b)?, kind: PlotKind::Built { upgrade, destroy }, tip });
    }
    let allowed = values::allowed(m, p)?;
    let potential = POTENTIAL.target().call(m, [p.addr(), 0])? as i32;
    let (count, locked) = vacant_count(page.plots.len(), limit, allowed, potential);
    if count > 0 {
        let tip = match &mismatch {
            Some(tip) => tip.clone(),
            None => empty_tip(m, p, permitted, controlled, !choices.is_empty())?,
        };
        page.plots.extend(std::iter::repeat_n(Plot::vacant(PlotKind::Empty, tip), count));
    }
    if locked {
        let required = REQUIRED.target().call(m, [p.addr()])? as i32;
        let available = locked_available(m, p, &choices)?;
        let tip = if let Some(tip) = mismatch {
            tip
        } else {
            let mut line =
                game_string::localized_with(m, c"BUIDLING_SLOT_UNLOCKED_AT_DEVELOPMENT".as_ptr() as usize, &[(c"VAL", required.to_string().as_bytes())])?;
            line.push(b'\n');
            text(line)?.into()
        };
        page.plots.push(Plot::vacant(PlotKind::Locked { required, available }, tip));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn locked_available_needs_an_extra_plot_even_with_an_empty_treasury() {
        extern "C" fn free(_: usize) -> usize {
            0
        }
        extern "C" fn extra(_: usize, out: usize, index: usize) -> usize {
            unsafe { *(out as *mut i32) = if index == EXTRA_PLOTS { 1000 } else { 0 } };
            out
        }
        // No country, price function or treasury is present in this image.
        let image = Image::new();
        image.function(FREE.target().rva(), free as *const ()).function(crate::modifiers::VALUE.rva(), extra as *const ());
        let province = Object::new(Province::SIZE);
        let building = Object::new(256);
        let p = Province::from_addr(province.at()).unwrap();
        let b = Building::from_addr(building.at()).unwrap();
        assert!(!locked_available(image.memory(), p, &[]).unwrap());
        assert!(locked_available(image.memory(), p, &[b]).unwrap());
    }

    #[test]
    fn building_description_and_cancellation_share_main_but_preserve_delayed_text() {
        extern "C" fn describe(_: usize, out: usize, owner: usize, detailed: usize, _: usize) -> usize {
            if owner == 7 && detailed == 1 {
                unsafe {
                    game_string::set_inline(out as *mut u8, b"main");
                    game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"effects");
                }
            }
            out
        }
        extern "C" fn cancel(_: usize, _: usize, actor: usize, out: usize) -> usize {
            if actor == 9 && unsafe { *(out as *const u8) == b'm' } {
                unsafe { game_string::set_inline(out as *mut u8, b"main+cancel") };
            }
            0
        }
        extern "C" fn free(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn drop_string(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image
            .function(DESCRIBE.target().rva(), describe as *const ())
            .function(CANCEL.target().rva(), cancel as *const ())
            .function(BUSY.target().rva(), free as *const ())
            .function(game_string::DESTROY_AT.rva(), drop_string as *const ());
        let province = Object::new(Province::SIZE);
        let building = Object::new(32);
        let owner = Object::new(32);
        let p = Province::from_addr(province.at()).unwrap();
        let b = Building::from_addr(building.at()).unwrap();
        let query = Query::selected(View::Province, p.addr()).unwrap();
        let page = Page::new(query, Tag(9), ProvinceId::new(1).unwrap(), Tag(7), Tag(7));
        let tip = building_tip(image.memory(), &page, Country::from_addr(owner.at()).unwrap(), p, b, false).unwrap();
        assert_eq!(tip.main.as_bytes(), b"main+cancel");
        assert_eq!(tip.delayed.as_bytes(), b"effects");
    }

    #[test]
    fn built_and_active_entries_consume_the_same_space_as_empty_plots() {
        assert_eq!(vacant_count(0, 12, 4, 8), (4, true));
        assert_eq!(vacant_count(1, 11, 3, 8), (2, true));
        assert_eq!(vacant_count(2, 4, 5, 9), (2, false));
        assert_eq!(vacant_count(2, 4, 2, 2), (0, false));
        assert_eq!(vacant_count(4, 3, 1, 2), (0, false));
    }
}
