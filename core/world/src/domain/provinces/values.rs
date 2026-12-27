//! Province figures and explanations from the buildings panel.
use super::*;
use crate::{
    commands::movement::SETTING,
    domain::{development::institutions::scaled_sources, internal::expansion::PROVOKE_DLC, CheckedCall},
    economy::{
        localized,
        Value::{Fixed, Integer, Text},
    },
    modifiers, Country,
};
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::functions::STATIC_MODIFIERS,
        world::{RevolutionCenter as Center, RevolutionManager, RevolutionTarget},
        ModifierType, ProvinceGeometry, StructVec,
    },
};

static NATIVE: CheckedCall<1> = CheckedCall::direct(0x139379c, "e8 7f 6f 07 ff", "Native buildings for the province owner");
static ALLOWED: CheckedCall<2> = CheckedCall::direct(0x1391ce0, "e8 2b 10 67 ff", "Available building plots and their sources");
static USED: CheckedCall<1> = CheckedCall::direct(0x1391cd2, "e8 d9 17 67 ff", "Occupied building plots");
static CAPACITY: CheckedCall<3> = CheckedCall::direct(0x139175d, "e8 3e cf 69 ff", "Province governing cost for its owner");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x139178d, "e8 ae 24 37 00", "Province figure at the specified precision");
static DEVELOPMENT: CheckedCall<5> = CheckedCall::direct(0x1394320, "e8 5b 8e 67 ff", "Development for governing cost");
static MODIFIER_NAME: CheckedCall<3> = CheckedCall::direct(0x13944aa, "e8 71 68 55 ff", "Localized modifier heading");
static COLOR: CheckedCall<3> = CheckedCall::direct(0x13949ed, "e8 6e ae 12 00", "Color the building plots heading");
static PERCENT: CheckedCall<5> = CheckedCall::direct(0x139466a, "e8 21 78 12 00", "Autonomy percentage for force limits");
static REVOLUTION_TIP: CheckedCall<4> = CheckedCall::direct(0x1394e42, "e8 e9 c8 00 00", "Revolution spread in the selected province");

const COUNTRY_COST: usize = 6;
const LOCAL_COST: usize = 7;
const COUNTRY_TIME: usize = 8;
const LOCAL_TIME: usize = 9;
const LAND: usize = 0x36;
const NAVAL: usize = 0x37;
const PLOTS: usize = 0xcb;
const EXTRA_COST: usize = 0x1a0;
const AUTONOMY: usize = 0x520;
const COMPANY_AUTONOMY: usize = 0x540;
const NAVAL_AUTONOMY: usize = 0x39;

pub(super) fn points() -> Vec<Point> {
    vec![
        NATIVE.point(),
        ALLOWED.point(),
        USED.point(),
        CAPACITY.point(),
        DECIMAL.point(),
        DEVELOPMENT.point(),
        MODIFIER_NAME.point(),
        COLOR.point(),
        PERCENT.point(),
        REVOLUTION_TIP.point(),
        Point::keep(0x1390d7c, "41 b8 07 00 00 00", "Province building cost").uses(&[LOCAL_COST]),
        Point::keep(0x1390da2, "41 b8 06 00 00 00", "Owner building cost").uses(&[COUNTRY_COST]),
        Point::keep(0x1391309, "41 b8 09 00 00 00", "Province building time").uses(&[LOCAL_TIME]),
        Point::keep(0x139132f, "41 b8 08 00 00 00", "Owner building time").uses(&[COUNTRY_TIME]),
        Point::keep(0x1391bdb, "41 b8 36 00 00 00", "Land force limit").uses(&[LAND]),
        Point::keep(0x1391c5a, "41 b8 37 00 00 00", "Naval force limit").uses(&[NAVAL]),
        Point::keep(0x139438e, "41 b8 a0 01 00 00", "Additional governing cost").uses(&[EXTRA_COST]),
        Point::keep(0x1394329, "4c 8b 49 28 49 83 c1 10", "Province name for governing cost").uses(&[Province::GEOMETRY, ProvinceGeometry::NAME]),
        Point::keep(0x1394809, "48 8b 88 40 05 00 00", "Trade company autonomy").uses(&[COMPANY_AUTONOMY]),
        Point::keep(0x1394812, "48 8b 88 20 05 00 00", "Ordinary province autonomy").uses(&[AUTONOMY]),
        Point::keep(0x1394819, "41 b8 39 00 00 00", "Naval force limit from autonomy").uses(&[NAVAL_AUTONOMY]),
        Point::keep(0x139498c, "48 8d 8b 20 4c 00 00", "Building plots heading").uses(&[PLOTS * ModifierType::SIZE]),
        Point::keep(0x13917b8, "48 8d 0d 85 e7 fa 00", "Emperor for provincial revolution").uses(&[PROVOKE_DLC]),
        Point::keep(0x13917da, "48 8b 59 20", "Center of revolution").uses(&[RevolutionManager::CENTER]),
        Point::keep(0x13917e7, "48 39 0b", "Check the center province").uses(&[Center::PROVINCE]),
        Point::keep(0x13917fb, "48 8b 53 10 48 63 43 1c", "Provinces receiving revolution spread")
            .uses(&[Center::TARGETS + containers::ARRAY_DATA, Center::TARGETS + containers::ARRAY_COUNT]),
        Point::keep(0x1391813, "48 8b 48 10 44 39 49 20", "Revolution spread target").uses(&[RevolutionTarget::PROVINCE, Province::ID]),
        Point::keep(0x1391866, "f6 81 5a 09 00 00 01", "Revolution present").uses(&[Province::REVOLUTION_FLAGS]),
        Point::keep(0x1391ab1, "8b 49 18", "Revolution spread progress").uses(&[RevolutionTarget::PROGRESS]),
    ]
}

// The game's owner predicate selects the same reform and tests it with the
// native flag enabled, including when the country lacks its own reform data.
pub(super) fn native(m: &Memory, owner: Country) -> GResult<bool> {
    Ok(NATIVE.target().call(m, [owner.addr()])? as u8 != 0)
}
pub(super) fn allowed(m: &Memory, p: Province) -> GResult<i32> {
    Ok(ALLOWED.target().call(m, [p.addr(), 0])? as i32)
}

fn decimal(m: &Memory, value: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const value as usize, digits, 0]))?.1)
}
fn modifier_name(m: &Memory, actor: Tag, index: usize) -> GResult<Vec<u8>> {
    let types = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "Missing modifier types".to_string())?;
    let kind = types.get(m, index, 4096)?.ok_or_else(|| "Missing province modifier type".to_string())?;
    // Explicit scope prevents the name producer from looking up a default viewer.
    Ok(game_string::written(m, |out| MODIFIER_NAME.target().call(m, [kind.addr(), out, actor.0 as usize]))?.1)
}

fn heading(m: &Memory, actor: Tag, index: usize) -> GResult<Vec<u8>> {
    let name = modifier_name(m, actor, index)?;
    Ok(game_string::with_string(m, &name, |input| {
        game_string::written(m, |out| COLOR.target().call(m, [out, c"Y".as_ptr() as usize, input])).map(|(_, bytes)| bytes)
    })?)
}

fn plots(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let (main, prefix) = if page.native_buildings {
        (game_string::localized(m, c"BUILDING_SLOT_UTILIZATION".as_ptr() as usize)?, modifier_name(m, page.actor, PLOTS)?)
    } else {
        (heading(m, page.actor, PLOTS)?, Vec::new())
    };
    // This producer appends to a single string and returns the count.
    let (count, delayed) = game_string::written(m, |out| {
        if !prefix.is_empty() {
            game_string::append_checked(m, out, &prefix)?;
        }
        ALLOWED.target().call(m, [p.addr(), out])
    })?;
    let count = count as i32;
    let label = if page.native_buildings {
        let used = USED.target().call(m, [p.addr()])? as i32;
        format!("{used} / {count}")
    } else {
        count.to_string()
    };
    page.put(Field::BuildAllowed, label)?;
    page.explain_pair(Field::BuildAllowed, main, delayed)
}

fn construction(m: &Memory, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    let country = modifiers::values(m, owner.addr())?;
    let province = p.modifiers().addr();
    for (field, national, local) in [(Field::BuildCost, COUNTRY_COST, LOCAL_COST), (Field::BuildTime, COUNTRY_TIME, LOCAL_TIME)] {
        let amount = modifiers::value(m, province, local as i32)?.wrapping_add(modifiers::value(m, country, national as i32)?);
        let mut label = if amount <= 0 { b"\xa7G".to_vec() } else { b"\xa7R+".to_vec() };
        label.extend(decimal(m, amount.wrapping_mul(100), 1)?);
        label.extend_from_slice(b"%\xa7!");
        page.put(field, label)?;

        let mut main = heading(m, page.actor, national)?;
        main.push(b'\n');
        main.extend(scaled_sources(m, country, national, false)?.as_bytes());
        main.extend(scaled_sources(m, province, local, false)?.as_bytes());
        page.explain(field, main)?;
    }
    Ok(())
}

fn governing(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let mut cost = 0i32;
    let owner = &raw const page.owner.0 as usize;
    CAPACITY.target().call(m, [p.addr(), &raw mut cost as usize, owner])?;
    page.put(Field::GoverningCost, decimal(m, cost, 1)?)?;
    let Some(geometry) = p.geometry(m)? else { return Ok(()) };
    let name = geometry.name().read(m)?;
    let mut dev = 0i32;
    DEVELOPMENT.target().call(m, [p.addr(), &raw mut dev as usize, 0, 1, 0])?;
    let main = localized(m, c"GOVERNING_COST_PROV", [(c"NAME", Text(&name)), (c"DEV", Fixed(dev))])?;
    let mut factor = 0i32;
    let (_, mut delayed) = game_string::written(m, |out| details::FACTOR.target().call(m, [p.addr(), &raw mut factor as usize, owner, out]))?;
    let extra = modifiers::value(m, p.modifiers().addr(), EXTRA_COST as i32)?;
    let sources = scaled_sources(m, p.modifiers().addr(), EXTRA_COST, false)?;
    delayed.extend(localized(m, c"GOVERNING_COST_PROV_EXTRA", [(c"VAL", Fixed(extra)), (c"MODIFIER", Text(sources.as_bytes()))])?.as_bytes());
    page.explain_pair(Field::GoverningCost, main.as_bytes(), delayed)
}

fn force_limits(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let autonomy = p.local_autonomy(m)?.max(p.autonomy_floor(m)?).min(p.autonomy_ceiling(m)?);
    let statics = STATIC_MODIFIERS.call(m, [])?;
    let offset = if p.hidden(m)? & Province::TRADE_COMPANY_BIT != 0 { COMPANY_AUTONOMY } else { AUTONOMY };
    let effect = modifiers::value(m, m.ptr(statics + offset)?, NAVAL_AUTONOMY as i32)?;
    let naval = -i64::from(effect) * i64::from(autonomy) / 1000 > 0;
    for (field, index, affected) in [(Field::LandLimit, LAND, autonomy > 0), (Field::NavalLimit, NAVAL, naval)] {
        let amount = modifiers::value(m, p.modifiers().addr(), index as i32)?;
        page.put(field, decimal(m, amount, 2)?)?;
        let mut main = heading(m, page.actor, index)?;
        main.push(b'\n');
        main.extend(scaled_sources(m, p.modifiers().addr(), index, false)?.as_bytes());
        let delayed = if affected {
            let ratio = -(autonomy / 100);
            let (_, percent) = game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const ratio as usize, 2, 1, 1]))?;
            game_string::localized_with(m, c"AFFECTED_BY_AUTONOMY".as_ptr() as usize, &[(c"AMT", &percent)])?
        } else {
            Vec::new()
        };
        page.explain_pair(field, main, delayed)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Revolution {
    pub center: bool,
    pub present: bool,
    pub progress: Option<i32>,
}

fn revolution(m: &Memory, world: crate::NativeWorld, p: Province, page: &mut Page) -> GResult<()> {
    if SETTING.call(m, [m.at(PROVOKE_DLC)])? as u8 == 0 {
        return Ok(());
    }
    let Some(manager) = world.revolution(m)? else { return Ok(()) };
    let mut state = Revolution { present: p.revolution_flags(m)? & 1 != 0, ..Revolution::default() };
    if let Some(center) = manager.center(m)? {
        state.center = center.province(m)? == Some(p);
        let targets = center.targets().slots(m, 65536)?;
        if state.center {
            let label = localized(m, c"SPREADING_TO_NEARBY_PROVINCES", [(c"VAL", Integer(targets.len() as i32))])?;
            page.put(Field::RevolutionCenter, label.as_bytes())?;
        }
        for target in targets.into_iter().flatten() {
            let Some(province) = target.province(m)? else { continue };
            if province.id(m)? == page.province.get() as i32 {
                let progress = target.progress(m)?;
                state.progress = Some(progress / 1000);
                let label = localized(m, c"REVOLUTION_PROGRESS_VALUE", [(c"VALUE", Fixed(progress))])?;
                page.put(Field::RevolutionProgress, label.as_bytes())?;
                break;
            }
        }
    }
    page.revolution = state;
    if state.center || state.present || state.progress.is_some() {
        // All three controls share the producer returning both strings.
        let tip = tooltip(m, |out| REVOLUTION_TIP.target().call(m, [out, manager.addr(), page.actor.0 as usize, p.addr()]))?;
        if !tip.main.is_empty() || !tip.delayed.is_empty() {
            let field = if state.center { Field::RevolutionCenter } else { Field::RevolutionSpread };
            page.explanations.push((field, tip.clone()));
            if state.progress.is_some() {
                page.explanations.push((Field::RevolutionProgress, tip));
            }
        }
    }
    Ok(())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let owner = crate::country(m, ctx, page.owner)?;
    plots(m, p, page)?;
    construction(m, p, owner, page)?;
    governing(m, p, page)?;
    force_limits(m, p, page)?;
    if !page.native_buildings {
        civic::infrastructure_choices(m, ctx, p, page)?;
        revolution(m, ctx.world, p, page)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn only_the_center_and_affected_provinces_publish_revolution_help() {
        extern "C" fn setting(at: usize) -> usize {
            unsafe { *(at as *const u8) as usize }
        }
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        extern "C" fn label(out: usize, _: usize, _: usize, _: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"label") };
            out
        }
        extern "C" fn explain(out: usize, _: usize, _: usize, _: usize) -> usize {
            unsafe {
                game_string::set_inline(out as *mut u8, b"main");
                game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"delay");
            }
            out
        }
        let image = Image::new();
        image
            .function(SETTING.rva(), setting as *const ())
            .function(REVOLUTION_TIP.target().rva(), explain as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), label as *const ());
        let origin = Object::new(Province::SIZE).i32(Province::ID, 1);
        let neighbor = Object::new(Province::SIZE).i32(Province::ID, 2);
        let other = Object::new(Province::SIZE).i32(Province::ID, 3);
        let target = Object::new(32).u64(RevolutionTarget::PROVINCE, neighbor.at() as u64).i32(RevolutionTarget::PROGRESS, 72_899);
        let center = Object::new(32)
            .u64(Center::PROVINCE, origin.at() as u64)
            .points_to(Center::TARGETS + containers::ARRAY_DATA, Object::new(8).points_to(0, target))
            .i32(Center::TARGETS + containers::ARRAY_COUNT, 1);
        let world = Object::new(crate::NativeWorld::REVOLUTION + 8)
            .points_to(crate::NativeWorld::REVOLUTION, Object::new(40).points_to(RevolutionManager::CENTER, center));
        let m = image.memory();
        let read = |object: &Object| {
            let p = Province::from_addr(object.at()).unwrap();
            let query = Query::selected(View::Province, p.addr()).unwrap();
            let mut page = Page::new(query, Tag(1), ProvinceId::new(p.id(m).unwrap() as u32).unwrap(), Tag(1), Tag(1));
            revolution(m, crate::NativeWorld::from_addr(world.at()).unwrap(), p, &mut page).unwrap();
            page
        };
        image.i32(PROVOKE_DLC, 0);
        assert_eq!(read(&origin).revolution, Revolution::default());
        image.i32(PROVOKE_DLC, 1);
        assert!(read(&origin).revolution.center);
        let page = read(&neighbor);
        assert_eq!(page.revolution.progress, Some(72));
        assert_eq!(page.explanations.len(), 2);
        for (_, tip) in page.explanations {
            assert_eq!(tip.main.as_bytes(), b"main");
            assert_eq!(tip.delayed.as_bytes(), b"delay");
        }
        assert!(read(&other).explanations.is_empty());
        other.set(Province::REVOLUTION_FLAGS, &[1]);
        let reached = read(&other);
        assert!(reached.revolution.present);
        assert_eq!(reached.explanations.len(), 1);
    }
}
