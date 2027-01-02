use super::{CheckedCall, ProvinceId, PublishedTopbar, Rva};
use crate::{
    economy::{GameText, SpriteFrame, MAX_GAME_TEXT_BYTES},
    envoys::{self, Kind},
    Country, GResult, Tag, World,
};
pub use eu4_harmony_core_domain::bar::{EnvoySlotTarget, IntDefine, GOLDEN_ERA_YEARS, MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::campaign::functions::COUNTRY_NAME, points::Point};
static DATE: CheckedCall<3> = CheckedCall::new(Rva(0x1432256), "e8 35 56 09 00", "format the top bar date");
static GLOW_RULE: CheckedCall<0> = CheckedCall::new(Rva(0x1435661), "e8 7a 3f cf fe", "shield rule enabled");
pub(super) static GLOW_TAG: CheckedCall<1> = CheckedCall::new(Rva(0x1435672), "e8 d9 99 39 ff", "shield glow eligibility");
static INCOME: CheckedCall<2> = CheckedCall::new(Rva(0x1435bec), "e8 8f 46 f3 fe", "top bar income items");
static EXPENSES: CheckedCall<2> = CheckedCall::new(Rva(0x1435c3d), "e8 5e 48 f3 fe", "top bar expense total");
pub(in crate::domain) static POWER_CAP: CheckedCall<2> = CheckedCall::new(Rva(0x1436aa1), "e8 da 87 f4 fe", "power cap");
static PROJECTION: CheckedCall<1> = CheckedCall::new(Rva(0x1432fd1), "e8 ea 23 00 00", "show projection instead of liberty desire");
static LIBERTY: CheckedCall<6> = CheckedCall::new(Rva(0x1433045), "e8 56 71 f9 fe", "displayed liberty desire");
static ADD_MONTHS: CheckedCall<2> = CheckedCall::new(Rva(0x1432e4c), "e8 df 51 09 00", "golden age extension");
pub(in crate::domain) static SCORE: CheckedCall<2> = CheckedCall::new(Rva(0x14329e7), "e8 44 3a e9 fe", "raw country score");
static SUFFIX: CheckedCall<1> = CheckedCall::new(Rva(0x1432a22), "e8 69 cc 2e 00", "ordinal suffix key");

const GLOW: usize = Country::SHIELD_GLOW;
use eu4_harmony_core_native::objects::Age;

pub trait ReadDefine: Sized {
    fn read(self, m: &Memory) -> GResult<i32>;
}
impl ReadDefine for IntDefine {
    fn read(self, m: &Memory) -> GResult<i32> {
        Ok(m.i32(m.at(self.rva()))?)
    }
}

const GREEN: usize = 0x233e2b8;
const RANKS: usize = 0xc5c;
const CAN_LOCATE: usize = 0x40;
const ASSIGNMENT: usize = 0x10;
const TARGET: usize = 0x38;
const OBSERVED_PLAYERS: usize = 0xa50;
const PLAYER_TAG: usize = 0x24;
const NEXT: usize = 0x60;
const NAME: usize = 0x38;
pub(super) fn points() -> Vec<Point> {
    vec![
        // Memory::at checks the callee separately from its call site.
        // Text, subjects and the native date helpers cover the other three.
        Point::keep(GLOW_RULE.target(), "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", GLOW_RULE.what),
        Point::keep(GLOW_TAG.target(), "48 89 4c 24 08 53 48 83 ec 20 48 8b d9", GLOW_TAG.what),
        Point::keep(INCOME.target(), "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56", INCOME.what),
        Point::keep(EXPENSES.target(), "40 53 48 81 ec 80 00 00 00 48 8b da", EXPENSES.what),
        Point::keep(POWER_CAP.target(), "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56", POWER_CAP.what),
        Point::keep(PROJECTION.target(), "48 8b 91 f0 18 00 00 48 8b c2 48 c1 e8 38 84 c0", PROJECTION.what),
        Point::keep(SCORE.target(), "48 89 5c 24 08 4c 8b 91 f0 0b 00 00 33 c0", SCORE.what),
        Point::keep(SUFFIX.target(), "44 8b c1 b8 67 66 66 66 f7 e9 c1 fa 02 8b c2", SUFFIX.what),
        DATE.point(),
        GLOW_RULE.point(),
        GLOW_TAG.point(),
        INCOME.point(),
        EXPENSES.point(),
        POWER_CAP.point(),
        PROJECTION.point(),
        LIBERTY.point(),
        ADD_MONTHS.point(),
        SCORE.point(),
        SUFFIX.point(),
        Point::keep(0x143567fusize, "0f b6 9b 8f 28 00 00", "shield glow flag").uses(&[GLOW]),
        Point::keep(0x1433016usize, "8b 3d b0 ab f0 00", "liberty desire ceiling").uses(const { &[MAX_LIBERTY_DESIRE.rva()] }),
        Point::keep(0x1433022usize, "8b 1d 7c ad f0 00", "liberty desire floor").uses(const { &[MIN_LIBERTY_DESIRE.rva()] }),
        Point::keep(0x1435f43usize, "48 8b 91 20 24 00 00 48 83 c2 10", "age title key").uses(&[crate::NativeWorld::AGE, Age::KEY]),
        Point::keep(0x1435faausize, "48 8b 90 20 24 00 00 8b 52 30", "age icon index").uses(&[crate::NativeWorld::AGE, Age::FRAME]),
        Point::keep(0x1432e13usize, "44 8b 82 88 27 00 00 41 81 f8 f8 77 9c 02", "golden age start and sentinel").uses(&[Country::GOLDEN_ERA_START]),
        Point::keep(0x1432e2cusize, "69 05 9a b4 f0 00 38 22 00 00", "golden age duration in years").uses(const { &[GOLDEN_ERA_YEARS.rva()] }),
        Point::keep(0x1432e3fusize, "8b 92 8c 27 00 00", "golden age extra months").uses(&[Country::GOLDEN_ERA_MONTHS]),
        Point::keep(0x1432470usize, "43 8b 84 34 5c 0c 00 00 3b 05 3a be f0 00", "score rank color").uses(&[GREEN, RANKS]),
        Point::keep(0x1437beeusize, "ff 50 40", "envoy can locate target").uses(&[CAN_LOCATE]),
        Point::keep(0x1437c16usize, "49 8b 5e 10", "envoy assignment").uses(&[ASSIGNMENT]),
        Point::keep(0x1437c1fusize, "48 8b 5b 38", "assignment target province").uses(&[TARGET]),
        Point::keep(0x1435603usize, "48 8b 89 50 0a 00 00", "players in observe mode").uses(&[OBSERVED_PLAYERS]),
        Point::keep(0x1435610usize, "48 8b 41 24", "player country").uses(&[PLAYER_TAG]),
        Point::keep(0x1435621usize, "48 8b 41 60", "next player").uses(&[NEXT]),
        Point::keep(0x143573ausize, "48 8d 59 38", "player display name").uses(&[NAME]),
    ]
}

pub(super) fn text(mut bytes: Vec<u8>) -> GResult<GameText> {
    if bytes.len() > MAX_GAME_TEXT_BYTES {
        log_once!("Truncating top bar text of {} bytes to fit {MAX_GAME_TEXT_BYTES} bytes", bytes.len());
        bytes.truncate(eu4_harmony_core_native::game_text::floor_boundary(&bytes, MAX_GAME_TEXT_BYTES));
    }
    GameText::from_vec(bytes).map_err(|_| "display text too long".to_string().into())
}
pub fn date_text(m: &Memory, date: i32) -> GResult<GameText> {
    let mut format = game_string::empty();
    let at = format.as_mut_ptr() as usize;
    game_string::append_checked(m, at, b"d w mw w y")?;
    game_string::with_output(m, |out| {
        DATE.target().call(m, [std::ptr::from_ref(&date) as usize, out, at])?;
        text(game_string::read_truncated(m, out, MAX_GAME_TEXT_BYTES)?)
    })
}

fn localized(m: &Memory, key: usize) -> GResult<Vec<u8>> {
    game_string::with_output(m, |out| {
        game_string::localize_into(m, out, key, 0, 0)?;
        Ok(game_string::read_truncated(m, out, MAX_GAME_TEXT_BYTES)?)
    })
}

fn nation(m: &Memory, ctx: &World, tag: Tag) -> GResult<GameText> {
    let name = COUNTRY_NAME.call(m, [std::ptr::from_ref(&tag.0) as usize, 0, 0, 0])?;
    let mut bytes = game_string::read_truncated(m, name, MAX_GAME_TEXT_BYTES)?;
    if ctx.player.observing() {
        let mut p = m.ptr(ctx.world.addr() + OBSERVED_PLAYERS)?;
        for _ in 0..crate::MAX_COUNTRY_TAG_SLOTS {
            if p == 0 {
                break;
            }
            if Tag(m.u64(p + PLAYER_TAG)?).index() == tag.index() {
                bytes.extend_from_slice(b" \xa7G / ");
                bytes.extend(game_string::read_truncated(m, p + NAME, MAX_GAME_TEXT_BYTES)?);
                bytes.extend_from_slice(b"\xa7!");
                break;
            }
            p = m.ptr(p + NEXT)?;
        }
    }
    text(bytes)
}
fn scalar(m: &Memory, call: &CheckedCall<2>, c: Country) -> GResult<i32> {
    let mut value = 0i32;
    call.target().call(m, [c.addr(), std::ptr::from_mut(&mut value) as usize])?;
    Ok(value)
}
pub(super) struct MonthlyBudget {
    pub income: i32,
    pub expenses: i32,
}

impl MonthlyBudget {
    pub fn balance(&self) -> i32 {
        self.income.wrapping_sub(self.expenses)
    }
}

pub(super) fn monthly_budget(m: &Memory, c: Country) -> GResult<MonthlyBudget> {
    let mut items = [0i32; 17];
    INCOME.target().call(m, [c.addr(), items.as_mut_ptr() as usize])?;
    let income = [0, 2, 4, 6, 7].into_iter().chain(9..=16).fold(0i32, |sum, i| sum.wrapping_add(items[i]));
    Ok(MonthlyBudget { income, expenses: scalar(m, &EXPENSES, c)? })
}

fn rank(m: &Memory, ctx: &World, tags: &[Tag], actor: Tag, score: i32) -> GResult<GameText> {
    if score <= 0 {
        return Ok(GameText::empty());
    }
    let special = crate::special_countries(m)?;
    let mut place = 1usize;
    for &other in tags {
        // A landless country with zero score can never beat a positive score.
        if other.index() != actor.index()
            && other.valid()
            && other.kind() != 7
            && !special.contains(&i32::from(other.index()))
            && scalar(m, &SCORE, crate::country(m, ctx, other)?)? > score
        {
            place += 1;
        }
    }
    let mut bytes = ordinal(m, place)?;
    bytes.push(b' ');
    text(bytes)
}

pub(in crate::domain) fn ordinal(m: &Memory, place: usize) -> GResult<Vec<u8>> {
    let mut bytes = place.to_string().into_bytes();
    bytes.extend(localized(m, SUFFIX.target().call(m, [place])?)?);
    Ok(bytes)
}

fn targets(m: &Memory, c: Country, kind: Kind) -> GResult<Box<[EnvoySlotTarget]>> {
    let province_id =
        |p: Option<crate::Province>| -> GResult<Option<ProvinceId>> { Ok(p.map(|p| p.id(m)).transpose()?.and_then(|id| ProvinceId::new(id as u32))) };
    envoys::published_entries(m, c, kind)?
        .into_iter()
        .map(|envoy| {
            if m.call(m.vslot(envoy, CAN_LOCATE)?, &[envoy])? & 255 == 0 {
                return Ok(EnvoySlotTarget::Unlocatable);
            }
            let assignment = m.ptr(envoy + ASSIGNMENT)?;
            if assignment == 0 {
                return Ok(EnvoySlotTarget::IdleCapital(province_id(c.capital(m)?)?));
            }
            let target = crate::Province::from_addr(m.ptr(assignment + TARGET)?);
            Ok(province_id(target)?.map_or(EnvoySlotTarget::AssignedWithoutProvince, EnvoySlotTarget::Province))
        })
        .collect()
}

pub fn topbar(m: &Memory, ctx: &World, c: Country, tags: &[Tag]) -> GResult<PublishedTopbar> {
    let mut bar = super::read_topbar(m, c, super::legitimacy_kind(m, c)?)?;
    // The game's DLC check can depend on the thread that loaded the save.
    bar.ages_enabled = crate::commands::movement::SETTING.call(m, [m.at(super::mechanics::ages::MANDATE_OF_HEAVEN)])? as u8 != 0;
    bar.government_reforms = super::mechanics::country_government_reforms(m, c)?;
    // 0x1435530 formats PlayerNationText and checks shield glow against the
    // viewer tag (O00 in observe mode), even when indexing slot 0 (REB).
    let tag = if ctx.player.acting().is_none() && ctx.player.seen_as().valid() { ctx.player.seen_as() } else { c.tag(m)? };
    bar.player_nation_text = nation(m, ctx, tag)?;
    bar.player_shield_glow =
        GLOW_RULE.target().call(m, [])? & 255 != 0 && GLOW_TAG.target().call(m, [tag.0 as usize])? & 255 != 0 && m.u8(c.addr() + GLOW)? != 0;
    bar.net_balance_negative = monthly_budget(m, c)?.balance() < 0;
    let cap = |i| POWER_CAP.target().call(m, [c.addr(), i]).map(|v| v as i32);
    bar.adm_power_cap = cap(0)?;
    bar.dip_power_cap = cap(1)?;
    bar.mil_power_cap = cap(2)?;
    if PROJECTION.target().call(m, [c.addr()])? & 255 == 0 {
        let mut raw = 0i32;
        LIBERTY.target().call(m, [c.addr(), std::ptr::from_mut(&mut raw) as usize, crate::modifiers::values(m, c.addr())?, 0, 0, 0])?;
        bar.liberty_desire_milli = Some(raw.max(MIN_LIBERTY_DESIRE.read(m)?).min(MAX_LIBERTY_DESIRE.read(m)?));
    }
    if let Some(age) = ctx.world.age(m)? {
        bar.age_title = text(localized(m, game_string::text_address(m, age.addr() + Age::KEY)?)?)?;
        bar.age_icon_frame = SpriteFrame::new(age.frame(m)?.wrapping_add(1));
    }
    let start = c.golden_era_start(m)?;
    if start > 0x29c77f8 {
        let mut end = start.wrapping_add(GOLDEN_ERA_YEARS.read(m)?.wrapping_mul(8760));
        ADD_MONTHS.target().call(m, [std::ptr::from_mut(&mut end) as usize, c.golden_era_months(m)? as usize])?;
        bar.in_golden_age = ctx.date < end;
    }
    let score = scalar(m, &SCORE, c)?;
    bar.score = score / 1000;
    bar.score_rank_text = rank(m, ctx, tags, tag, score)?;
    let threshold = m.i32(m.at(GREEN))?;
    bar.score_all_ranks_green = true;
    for i in 0..3 {
        bar.score_all_ranks_green &= m.i32(c.addr() + RANKS + i * 4)? <= threshold;
    }
    bar.colonist_targets = targets(m, c, Kind::Colonist)?;
    bar.merchant_targets = targets(m, c, Kind::Merchant)?;
    bar.missionary_targets = targets(m, c, Kind::Missionary)?;
    bar.diplomat_targets = targets(m, c, Kind::Diplomat)?;
    Ok(bar)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::points::Checked;

    #[test]
    fn overlong_top_bar_text_ends_at_a_game_character_boundary() {
        let mut name = vec![b'a'; MAX_GAME_TEXT_BYTES - 1];
        name.extend_from_slice("界".as_bytes());
        assert_eq!(text(name).unwrap().as_bytes(), vec![b'a'; MAX_GAME_TEXT_BYTES - 1]);
        assert_eq!(text(vec![0xe9; MAX_GAME_TEXT_BYTES + 1]).unwrap().byte_len(), MAX_GAME_TEXT_BYTES);
    }

    #[test]
    fn the_top_bar_bounds_large_native_names_and_envoy_pools() {
        use crate::{player::Player, CountryTable, NativeWorld};
        use eu4_harmony_core_native::test_image::{Image, Object};
        use std::cell::Cell;
        thread_local! { static NAME: Cell<usize> = const { Cell::new(0) }; }
        extern "C" fn nation_name(_: usize, _: usize, _: usize, _: usize) -> usize {
            NAME.get()
        }
        extern "C" fn disabled() -> usize {
            0
        }
        extern "C" fn no(_: usize) -> usize {
            0
        }
        extern "C" fn yes(_: usize) -> usize {
            1
        }
        extern "C" fn zero(_: usize, _: usize) -> usize {
            0
        }

        let image = Image::new();
        let bytes = vec![b'x'; (1 << 20) + 1];
        let name = Object::new(game_string::OBJECT)
            .u64(0, bytes.as_ptr() as u64)
            .u64(game_string::SIZE, bytes.len() as u64)
            .u64(game_string::CAPACITY, bytes.len() as u64);
        NAME.set(name.at());
        let tag = Tag(0x0100_0001_0041_5246);
        let envoy = Object::new(32).points_to(0, Object::new(CAN_LOCATE + 8).u64(CAN_LOCATE, no as *const () as usize as u64));
        let mut entries = vec![envoy.at() as u64; 1000];
        entries.push(0);
        let pool = Object::new(64).vector(envoys::ENVOYS, &entries);
        let country = Object::new(0x3000).u64(Country::TAG, tag.0).points_to(envoys::POOLS, Object::new(32).points_to(Kind::Colonist as usize, pool));
        let world = Object::new(NativeWorld::AGE + 8);
        let table = Object::new(16).u64(8, country.at() as u64);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            date: 0,
            player: Player::Plays(tag),
        };
        image
            .function(crate::commands::movement::SETTING.rva(), yes as *const ())
            .function(super::super::REFORMS.target().rva(), no as *const ())
            .function(super::super::NOMAD.target().rva(), no as *const ())
            .function(super::super::HAS_MERITOCRACY.target().rva(), yes as *const ())
            .function(COUNTRY_NAME.rva(), nation_name as *const ())
            .function(GLOW_RULE.target().rva(), disabled as *const ())
            .function(INCOME.target().rva(), zero as *const ())
            .function(EXPENSES.target().rva(), zero as *const ())
            .function(POWER_CAP.target().rva(), zero as *const ())
            .function(PROJECTION.target().rva(), yes as *const ())
            .function(SCORE.target().rva(), zero as *const ())
            .i32(GREEN, 1);
        let bar = crate::domain::topbar(image.memory(), &ctx, Country::from_addr(country.at()).unwrap(), &[tag]).unwrap();
        assert!(bar.ages_enabled);
        assert_eq!(bar.player_nation_text.as_bytes(), &bytes[..MAX_GAME_TEXT_BYTES]);
        assert!(bar.score_all_ranks_green);
        assert_eq!(bar.colonists, envoys::EnvoyCount { total: 1000, free: 1000 });
        assert_eq!(bar.colonist_targets.len(), 1000);
    }

    #[test]
    fn envoy_pool_preserves_positions_and_only_idle_envoys_use_the_capital() {
        use crate::Province;
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn can_locate(_: usize) -> usize {
            1
        }

        let image = Image::new();
        let assignment = Object::new(TARGET + 8);
        let envoy = Object::new(32)
            .points_to(0, Object::new(CAN_LOCATE + 8).u64(CAN_LOCATE, can_locate as *const () as usize as u64))
            .u64(ASSIGNMENT, assignment.at() as u64);
        extern "C" fn unavailable(_: usize) -> usize {
            0
        }
        let skipped = Object::new(32).points_to(0, Object::new(CAN_LOCATE + 8).u64(CAN_LOCATE, unavailable as *const () as usize as u64));
        let idle = Object::new(32).points_to(0, Object::new(CAN_LOCATE + 8).u64(CAN_LOCATE, can_locate as *const () as usize as u64));
        let pool = Object::new(64).vector(envoys::ENVOYS, &[skipped.at() as u64, idle.at() as u64, envoy.at() as u64, skipped.at() as u64]);
        let country = Object::new(0x1500)
            .points_to(envoys::POOLS, Object::new(32).points_to(Kind::Colonist as usize, pool))
            .points_to(Country::CAPITAL, Object::new(64).i32(Province::ID, 183));
        let c = Country::from_addr(country.at()).unwrap();
        let province = Object::new(64);
        use EnvoySlotTarget::{AssignedWithoutProvince, IdleCapital, Unlocatable};
        for (ptr, raw, expected) in [
            (0, 0, AssignedWithoutProvince),
            (province.at(), -1, AssignedWithoutProvince),
            (province.at(), 42, EnvoySlotTarget::Province(ProvinceId::new(42).unwrap())),
        ] {
            assignment.set(TARGET, &ptr.to_le_bytes());
            province.set(Province::ID, &i32::to_le_bytes(raw));
            assert_eq!(&*targets(image.memory(), c, Kind::Colonist).unwrap(), &[Unlocatable, IdleCapital(ProvinceId::new(183)), expected, Unlocatable]);
        }
    }

    #[test]
    fn top_bar_calls_check_their_function_entries() {
        let checked = Checked::of(&points());
        for target in [
            GLOW_RULE.target().rva(),
            GLOW_TAG.target().rva(),
            INCOME.target().rva(),
            EXPENSES.target().rva(),
            POWER_CAP.target().rva(),
            PROJECTION.target().rva(),
            SCORE.target().rva(),
            SUFFIX.target().rva(),
        ] {
            assert!(checked.contains(target), "unchecked top bar function {target:#x}");
        }
    }

    #[test]
    fn observe_mode_without_country_in_view_reads_the_indexed_country_slot_with_observer_identity() {
        use crate::{player::Player, CountryTable, NativeWorld};
        use eu4_harmony_core_native::{
            objects::campaign::tag,
            test_image::{Image, Object},
        };
        use std::cell::Cell;

        thread_local! {
            static LAST_NAME_TAG: Cell<u64> = const { Cell::new(0) };
            static OBSERVER_NAME: Cell<usize> = const { Cell::new(0) };
        }
        extern "C" fn nation_name(tag_ptr: usize, _: usize, _: usize, _: usize) -> usize {
            LAST_NAME_TAG.set(unsafe { *(tag_ptr as *const u64) });
            OBSERVER_NAME.get()
        }
        extern "C" fn disabled() -> usize {
            0
        }
        extern "C" fn no(_: usize) -> usize {
            0
        }
        extern "C" fn yes(_: usize) -> usize {
            1
        }
        extern "C" fn zero(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn select_cost(_: usize, out: usize, _: usize) -> usize {
            unsafe { *(out as *mut i32) = 100_000 };
            out
        }

        let tag_of = |letters: &[u8; 3], index: u16, kind: u8| {
            let mut bytes = [0u8; 8];
            bytes[..3].copy_from_slice(letters);
            Tag(u64::from_le_bytes(bytes) | u64::from(index) << tag::INDEX | u64::from(kind) << tag::KIND | 1u64 << tag::VALID)
        };
        let reb = tag_of(b"REB", 0, 0);
        let observer = tag_of(b"O00", 0, NativeWorld::OBSERVE);
        let image = Image::new();
        let label = b"Observer";
        let name = Object::new(game_string::OBJECT).u64(0, label.as_ptr() as u64).u64(game_string::SIZE, label.len() as u64).u64(game_string::CAPACITY, 16);
        OBSERVER_NAME.set(name.at());

        use crate::domain::governance::reforms;
        let gov_type = Object::new(0x90).i32(reforms::TIERS + eu4_harmony_core_native::containers::ARRAY_COUNT, 5);
        let gov = Object::new(0x60).u64(reforms::TYPE, gov_type.at() as u64);
        let slot_zero = Object::new(0xa000)
            .u64(Country::TAG, reb.0)
            .u64(Country::GOVERNMENT, gov.at() as u64)
            .i32(reforms::REFORM_PROGRESS, 96_000)
            .points_to(envoys::POOLS, Object::new(32));
        let table = Object::new(16).u64(0, slot_zero.at() as u64);
        let world = Object::new(NativeWorld::AGE + 8);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            date: 0,
            player: Player::Observes { own: observer, in_view: None },
        };
        image
            .function(crate::commands::movement::SETTING.rva(), yes as *const ())
            .function(super::super::REFORMS.target().rva(), no as *const ())
            .function(super::super::NOMAD.target().rva(), no as *const ())
            .function(super::super::HAS_MERITOCRACY.target().rva(), no as *const ())
            .function(super::super::DEVOTION_REFORM.target().rva(), no as *const ())
            .function(super::super::REPUBLIC.target().rva(), no as *const ())
            .function(super::super::MONARCHY.target().rva(), no as *const ())
            .function(COUNTRY_NAME.rva(), nation_name as *const ())
            .function(GLOW_RULE.target().rva(), disabled as *const ())
            .function(INCOME.target().rva(), zero as *const ())
            .function(EXPENSES.target().rva(), zero as *const ())
            .function(POWER_CAP.target().rva(), zero as *const ())
            .function(PROJECTION.target().rva(), yes as *const ())
            .function(SCORE.target().rva(), zero as *const ())
            .function(reforms::SELECT_COST.rva(), select_cost as *const ())
            .function(0x7b1b50, no as *const ())
            .i32(GREEN, 1);

        let seen = crate::viewer_country(image.memory(), &ctx).unwrap().expect("observer slot");
        assert_eq!(seen.addr(), slot_zero.at());
        let bar = crate::domain::topbar(image.memory(), &ctx, seen, &[reb]).unwrap();
        assert_eq!(LAST_NAME_TAG.get(), observer.0);
        assert_eq!(bar.player_nation_text.as_bytes(), b"Observer");
        assert_eq!(bar.government_reforms.progress, Some(96));
    }
}
