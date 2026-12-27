//! Strip order follows the native slot counter. Unavailable panels never
//! reserve space. The viewer, including the country in view, owns discovery.
use super::capture::{localized, nation};
use super::{curia, empire, parliament, GameText, Window};
use crate::{country, domain::CheckedCall, Country, GResult, Tag, World};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    points::{GameFunction, Point},
};
static SLOT_NUMBER: CheckedCall<2> = CheckedCall::direct(0x830efc, "e8 9f 2a ed 00", "Format the floating button number");
pub(super) const PARLIAMENT_NAME: GameFunction<2> = GameFunction::at(0x961e20);
const NATIVE: GameFunction<1> = GameFunction::at(0x40a720);
pub(super) const REFORM_DLC: GameFunction<0> = GameFunction::at(0x9759c0);
const HAS_PARLIAMENT: GameFunction<1> = GameFunction::at(0x9623a0);
const BLESSINGS: GameFunction<1> = GameFunction::at(0xa7fe50);
pub(super) const HOLY_SITES: GameFunction<1> = GameFunction::at(0xa7fed0);
pub(super) const DOOM: GameFunction<1> = GameFunction::at(0x9a4c0);
const PAPAL: usize = 0x110;
const FACTION_COUNT: usize = 0x21a8;
pub(in crate::domain) const REVOLUTION: usize = crate::NativeWorld::REVOLUTION;
pub(super) const REFORMS: usize = 0x58b;
const REFORM_LIST: usize = 0x1450;
const CELESTIAL_GONE: usize = 0x1b90;
pub(super) const DOOM_VALUE: usize = 0xfc8;
pub(super) const REFORMED: usize = 0x28a7;
const AUTHORITY: usize = 0x58a;
pub(super) const AUTHORITY_VALUE: usize = 0xfcc;
const SEATS: usize = 0x4c;
const RELIGION_NAME: usize = 0x90;
const MERCHANT: GameFunction<1> = GameFunction::at(0x7acfa0);
const REVOLUTIONARY: GameFunction<1> = GameFunction::at(0x7ac230);
const ZEAL: GameFunction<1> = GameFunction::at(0x7ae860);
const REVOLUTION_CENTER: usize = 0x20;
const REVOLUTIONARY_ZEAL: usize = 0x60;
pub(super) fn points() -> Vec<Point> {
    vec![
        SLOT_NUMBER.point(),
        Point::keep(PARLIAMENT_NAME, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 4c", "Parliament name"),
        Point::keep(MERCHANT, "40 53 48 83 ec 60 48 8b 99 10 01 00 00 48 85 db", "Merchant republic factions"),
        Point::keep(REVOLUTIONARY, "40 53 48 83 ec 60 48 8b d9 e8 a2 01 00 00 84 c0", "Revolutionary republic factions"),
        Point::keep(ZEAL, "48 89 5c 24 08 57 48 83 ec 60 48 8b f9 80 3d d0", "Government uses revolutionary zeal"),
        Point::keep(0x80c9b1, "48 8b 88 70 74 00 00 48 8b 51 20", "Revolution center province slot").uses(&[REVOLUTION, REVOLUTION_CENTER]),
        Point::keep(NATIVE, "40 53 48 83 ec 20 48 8b 99 20 14 00 00 48 85 db", "Native government on the panel button strip"),
        Point::keep(REFORM_DLC, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 80", "Religious reform expansion"),
        Point::keep(HAS_PARLIAMENT, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 e8 0e 34", "Active parliament"),
        Point::keep(BLESSINGS, "40 57 48 83 ec 20 80 3d c3 00 8c 01 00 48 8b f9", "Religion uses blessings"),
        Point::keep(HOLY_SITES, "40 57 48 83 ec 20 80 3d 43 00 8c 01 00 48 8b f9", "Religion uses holy sites"),
        Point::keep(DOOM, "40 53 48 83 ec 20 80 b9 a7 28 00 00 00 48 8b d9", "Country shows doom"),
        Point::keep(0x80ca5e, "80 b9 10 01 00 00 00", "Religion uses papacy").uses(&[PAPAL]),
        Point::keep(0x80ca8d, "41 8b 84 24 a8 21 00 00", "Country faction count").uses(&[FACTION_COUNT]),
        Point::keep(0x80cb40, "48 8b bf 70 74 00 00", "Revolution target").uses(&[REVOLUTION]),
        Point::keep(0x80cbbd, "80 b9 8b 05 00 00 00", "Religion has reforms").uses(&[REFORMS]),
        Point::keep(0x80cbcf, "49 8b 8c 24 58 14 00 00 49 2b 8c 24 50 14 00 00", "Religious reforms vector").uses(&[REFORM_LIST]),
        Point::keep(0x80cc43, "41 80 bd 90 1b 00 00 00", "Celestial Empire dismantled").uses(&[CELESTIAL_GONE]),
        Point::keep(0x80d373, "41 f7 ac 24 c8 0f 00 00", "Doom").uses(&[DOOM_VALUE]),
        Point::keep(0x80d37d, "41 80 bc 24 a7 28 00 00 00", "Religion reformed").uses(&[REFORMED]),
        Point::keep(0x80d390, "80 b8 8a 05 00 00 00", "Religion has authority").uses(&[AUTHORITY]),
        Point::keep(0x80d3b7, "41 f7 ac 24 cc 0f 00 00", "Religious authority").uses(&[AUTHORITY_VALUE]),
        Point::keep(0x80d431, "8b 70 4c", "Number of seats").uses(&[SEATS]),
        Point::keep(0x80d3a2, "49 8b 84 24 f0 18 00 00", "Overlord tag").uses(&[Country::OVERLORD]),
        Point::keep(0x80d474, "48 81 c1 90 00 00 00", "Blessing religion key").uses(&[RELIGION_NAME]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripKind {
    Panel(Window),
    Factions(FactionLayout),
    Revolution { target: Tag, center: Option<crate::domain::ProvinceId> },
    ReligiousReforms,
    Blessings,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactionLayout {
    Country([u8; 3]),
    Merchant,
    Revolutionary,
}
impl FactionLayout {
    pub fn template(self) -> Vec<u8> {
        match self {
            Self::Country(tag) => [tag.as_slice(), b"_faction_view"].concat(),
            Self::Merchant => b"merchant_republic_faction_view".to_vec(),
            Self::Revolutionary => b"revolutionary_republic_faction_view".to_vec(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub kind: StripKind,
    pub frame: i32,
    pub number: GameText,
    pub main_tooltip: GameText,
    pub delayed_tooltip: GameText,
    pub glow: bool,
}
impl Slot {
    pub(super) fn bytes(&self) -> usize {
        self.number.byte_len() + self.main_tooltip.byte_len() + self.delayed_tooltip.byte_len()
    }
}

fn tooltip(m: &Memory, ctx: &World, c: Country, kind: StripKind) -> GResult<(GameText, GameText)> {
    use StripKind::Panel;
    let mut delayed = GameText::empty();
    let yellow = |key| -> GResult<Vec<u8>> { Ok([b"\xa7Y".as_slice(), localized(m, key)?.as_bytes(), b"\xa7!"].concat()) };
    let main = match kind {
        Panel(Window::Papacy) => {
            let influence = format!("{:.2}", f64::from(c.papal_influence(m)?) / 1000.);
            delayed = GameText::from_vec(game_string::localized_with(m, c"M_VATICAN_BUTTON_DRO".as_ptr() as usize, &[(c"VALUE", influence.as_bytes())])?)?;
            localized(m, "M_VATICAN_BUTTON")?
        }
        Panel(Window::Empire) => {
            let authority = m.i32(ctx.world.addr() + empire::HRE + empire::field::VALUE)? / 1000;
            delayed =
                GameText::from_vec(game_string::localized_with(m, c"M_HRE_BUTTON_DRO".as_ptr() as usize, &[(c"VALUE", authority.to_string().as_bytes())])?)?;
            localized(m, "M_HRE_BUTTON")?
        }
        StripKind::Factions(_) | Panel(Window::Factions) => localized(m, "M_FACTION_BUTTON")?,
        Panel(Window::Natives) => GameText::from_vec(yellow("HEADER_NATIVES")?)?,
        StripKind::ReligiousReforms | Panel(Window::ReligiousReforms) => GameText::from_vec(yellow("HEADER_RELIGIOUS_REFORMS")?)?,
        Panel(Window::Parliament) => {
            let par = m.ptr(c.addr() + parliament::PARLIAMENT)?;
            let name = game_string::written(m, |out| PARLIAMENT_NAME.call(m, [par, out]))?.1;
            GameText::from_vec(game_string::localized_with(m, c"M_PARLIAMENT_BUTTON".as_ptr() as usize, &[(c"NAME", &name)])?)?
        }
        StripKind::Blessings | Panel(Window::Blessings) => localized(m, "M_BLESSINGS_AND_HOLY_SITES")?,
        Panel(Window::Celestial) => localized(m, "CELESTIAL_EMPIRE")?,
        StripKind::Revolution { target, .. } => {
            let mut main = yellow("revolution_target")?;
            main.push(b'\n');
            main.extend(game_string::localized_with(m, c"REVOLUTION_IS_TAKING_PLACE".as_ptr() as usize, &[(c"WHERE", nation(m, target)?.as_bytes())])?);
            GameText::from_vec(main)?
        }
        Panel(Window::Ages | Window::GreatPowers | Window::TriggeredModifiers | Window::CountryHistory) => GameText::empty(),
    };
    Ok((main, delayed))
}

fn discovered(m: &Memory, c: Country, viewer: Tag) -> GResult<bool> {
    if !viewer.normal() {
        return Ok(true);
    }
    match c.capital(m)? {
        Some(p) => crate::domain::discovered(m, p, viewer),
        None => Ok(false),
    }
}

fn visible_empire(m: &Memory, ctx: &World, offset: usize, gone: usize) -> GResult<bool> {
    let w = ctx.world.addr();
    if m.u8(w + gone)? != 0 {
        return Ok(false);
    }
    let emperor = Tag(m.u64(w + offset + empire::field::EMPEROR)?);
    if ctx.player.acting().is_none() {
        // Observe mode bypasses discovery. Only the Celestial Empire
        // checks the validity byte separately from the dismantled flag.
        return Ok(offset == empire::HRE || emperor.valid());
    }
    if !emperor.normal() {
        return Ok(false);
    }
    discovered(m, country(m, ctx, emperor)?, ctx.player.seen_as())
}

pub(super) fn shows_authority(m: &Memory, country: Country, religion: usize) -> GResult<bool> {
    Ok(m.u8(country.addr() + REFORMED)? == 0 && m.u8(religion + AUTHORITY)? != 0 && REFORM_DLC.call(m, [])? as u8 != 0 && !country.overlord(m)?.valid())
}

pub(super) fn read(m: &Memory, ctx: &World) -> GResult<Box<[Slot]>> {
    let tag = ctx.player.seen_as();
    // 0x80c9f0 indexes the country table even without a country in view.
    // The observer's special tag need not match the tag stored in that slot.
    let country = if ctx.player.acting().is_none() {
        let Ok(index) = usize::try_from(tag.index()) else { return Ok(Box::default()) };
        let Some(country) = ctx.countries.get(m, index)? else { return Ok(Box::default()) };
        country
    } else {
        country(m, ctx, tag)?
    };
    let c = country.addr();
    let w = ctx.world.addr();
    let Some(religion) = country.state_religion(m)? else { return Ok(Box::default()) };
    let r = religion.addr();
    let mut slots = Vec::with_capacity(8);
    let mut add = |kind, frame, value: Option<i32>, glow| -> GResult<()> {
        let (main_tooltip, delayed_tooltip) = tooltip(m, ctx, country, kind)?;
        let number = match value {
            Some(n) => GameText::from_vec(game_string::written(m, |out| SLOT_NUMBER.target().call(m, [out, n as usize]))?.1)?,
            None => GameText::empty(),
        };
        slots.push(Slot { kind, frame, number, main_tooltip, delayed_tooltip, glow });
        Ok(())
    };
    use StripKind::Panel;
    if m.u8(r + PAPAL)? != 0 && curia::papacy(m, country)?.is_some_and(|context| context.curia != 0 && m.u8(context.curia + curia::CURIA_ACTIVE) == Ok(1)) {
        add(Panel(Window::Papacy), 1, Some(country.papal_influence(m)? / 1000), false)?;
    }
    if visible_empire(m, ctx, empire::HRE, empire::world_field::GONE)? {
        let hre = w + empire::HRE;
        let mut glow = false;
        if Tag(m.u64(hre + empire::field::EMPEROR)?) == tag {
            for at in empire::offered(m, tag, empire::HRE_TOKEN)? {
                if empire::MAY_PASS.call(m, [hre, tag.0 as usize, at, 0])? as u8 != 0 {
                    glow = true;
                    break;
                }
            }
        }
        add(Panel(Window::Empire), 3, Some(m.i32(hre + empire::field::VALUE)? / 1000), glow)?;
    }
    let revolution = m.ptr(w + REVOLUTION)?;
    if m.i32(c + FACTION_COUNT)? > 0 {
        let reforms = crate::domain::REFORMS.target().call(m, [c])?;
        let layout = if reforms != 0 && MERCHANT.call(m, [reforms])? as u8 != 0 {
            FactionLayout::Merchant
        } else if reforms != 0 && revolution != 0 && Tag(m.u64(revolution)?) == tag && REVOLUTIONARY.call(m, [reforms])? as u8 != 0 {
            FactionLayout::Revolutionary
        } else {
            FactionLayout::Country(tag.letters())
        };
        add(StripKind::Factions(layout), 2, None, false)?
    }
    if revolution != 0 {
        let target = Tag(m.u64(revolution)?);
        if target.normal() && discovered(m, country, target)? {
            let center_slot = m.ptr(revolution + REVOLUTION_CENTER)?;
            let center = if center_slot != 0 {
                eu4_harmony_core_native::objects::Province::from_addr(m.ptr(center_slot)?)
                    .and_then(|p| p.id(m).ok())
                    .and_then(|id| crate::domain::ProvinceId::new(id as u32))
            } else {
                None
            };
            let target_country = crate::country(m, ctx, target)?;
            let target_reforms = crate::domain::REFORMS.target().call(m, [target_country.addr()])?;
            let value = if target_reforms != 0 && ZEAL.call(m, [target_reforms])? as u8 != 0 {
                Some(m.i32(target_country.addr() + REVOLUTIONARY_ZEAL)? / 1000)
            } else {
                None
            };
            add(StripKind::Revolution { target, center }, 4, value, false)?
        }
    }
    let native = NATIVE.call(m, [c])? as u8 != 0;
    let reforms = m.u8(r + REFORMS)? != 0 && REFORM_DLC.call(m, [])? as u8 != 0 && m.ptr(c + REFORM_LIST + 8)?.saturating_sub(m.ptr(c + REFORM_LIST)?) >= 32;
    if native || reforms {
        let value = if DOOM.call(m, [c])? as u8 != 0 {
            Some(m.i32(c + DOOM_VALUE)? / 1000)
        } else if shows_authority(m, country, r)? {
            Some(m.i32(c + AUTHORITY_VALUE)? / 1000)
        } else {
            None
        };
        add(if native { Panel(Window::Natives) } else { StripKind::ReligiousReforms }, 5, value, false)?
    }
    let par = m.ptr(c + parliament::PARLIAMENT)?;
    if par != 0 && HAS_PARLIAMENT.call(m, [par])? as u8 != 0 {
        add(Panel(Window::Parliament), 6, Some(m.i32(par + SEATS)?), false)?
    }
    if BLESSINGS.call(m, [r])? as u8 != 0 || HOLY_SITES.call(m, [r])? as u8 != 0 {
        let frame = if game_string::key(m, r + RELIGION_NAME)? == "zoroastrian" { 10 } else { 7 };
        add(StripKind::Blessings, frame, None, false)?
    }
    if visible_empire(m, ctx, empire::CELESTIAL, CELESTIAL_GONE)? {
        add(Panel(Window::Celestial), 8, Some(m.i32(w + empire::CELESTIAL + empire::field::VALUE)? / 1000), false)?
    }
    Ok(slots.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::mechanics::{evaluate, Query, Snapshot},
        player::Player,
        CountryTable, NativeWorld,
    };
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn observer_strip_reads_the_special_country_slot_and_publishes_live_mandate() {
        extern "C" fn zero(_: usize) -> usize {
            0
        }
        extern "C" fn decimal(out: *mut u8, value: i32) {
            unsafe { game_string::set_inline(out, value.to_string().as_bytes()) };
        }
        extern "C" fn localize(out: *mut u8, _: usize, _: usize, _: usize) {
            unsafe { game_string::set_inline(out, b"test") };
        }
        let image = Image::new();
        image
            .function(NATIVE.rva(), zero as *const ())
            .function(BLESSINGS.rva(), zero as *const ())
            .function(HOLY_SITES.rva(), zero as *const ())
            .function(SLOT_NUMBER.target().rva(), decimal as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), zero as *const ());
        let m = image.memory();
        let world = Object::new(REVOLUTION + 8).u64(empire::CELESTIAL + empire::field::EMPEROR, 0x0100_0002_0047_4e4d);
        let observer = Object::new(0x2a00).points_to(Country::STATE_RELIGION, Object::new(0x600));
        let table = Object::new(16).points_to(8, observer);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            countries: CountryTable::from_addr(table.at()).unwrap(),
            player: Player::Observes { own: Tag(0x0107_0001_0053_424f), in_view: None },
        };
        assert!(visible_empire(m, &ctx, empire::HRE, empire::world_field::GONE).unwrap());
        world.set(empire::world_field::GONE, &[1]);
        for (value, expected) in [(0i32, "0"), (67_999, "67")] {
            world.set(empire::CELESTIAL + empire::field::VALUE, &value.to_le_bytes());
            let Snapshot::Strip { slots, .. } = evaluate(m, &ctx, &Query::Strip).unwrap() else { panic!() };
            assert_eq!(slots.len(), 1);
            assert_eq!(slots[0].kind, StripKind::Panel(Window::Celestial));
            assert_eq!(slots[0].number.as_bytes(), expected.as_bytes());
        }
        world.set(CELESTIAL_GONE, &[1]);
        assert!(read(m, &ctx).unwrap().is_empty());
    }
}
